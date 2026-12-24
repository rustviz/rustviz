//! The projection to rows takes mark identifiers along with each
//! contraction. It does not match events by row, name or kind.
use super::graph_lines::{lines as l, rows::Kind, strokes::stretches};
use super::{explain,events,hide,ledger::*};
use crate::checker::*;
use rustviz_words::{Caption,Event,Fact,How,Stretch,State as Status};
use serde::Serialize;
use std::collections::{BTreeMap,BTreeSet};

#[derive(Clone,Debug,Default,Serialize)]
pub(crate) struct Mark {
    pub causes: Vec<Reason>,
}
impl Mark {
    pub(crate) fn text(&self) -> Caption {
        rustviz_words::caption(self.causes.iter().map(|r| &r.data))
    }
    fn add(&mut self, reason:Reason) {
        if !self.causes.contains(&reason) { self.causes.push(reason); }
    }
}

/// A stretch has exactly one of the checker's states. In particular a
/// waiting lane has no claim about the value and no arm condition.
#[derive(Clone, Debug, Serialize)]
pub(crate) struct Line {
    pub site:Evidence,
    pub stretch:Stretch,
}
impl Line {
    pub fn mark(&self)->Mark {
        Mark { causes:vec![Reason {site:self.site.clone(),data:Fact::State(self.stretch.clone())}] }
    }
}

#[derive(Clone,Debug)]
pub(crate) struct Shown {
    pub slot:Slot,
    pub header:Mark,
    pub drawn:l::Drawn,
    pub lines:Vec<Vec<Line>>,
    pub dots:Vec<Mark>,
}

#[derive(Clone,Copy,Debug,PartialEq,Eq,PartialOrd,Ord,Serialize)]
pub(crate) enum End { Dot(usize,usize),Call(Point),Caller }

#[derive(Clone,Debug,Serialize)]
pub(crate) struct Arrow {
    pub from:End,
    pub to:End,
    pub what:What,
    pub at:Point,
    pub mark:Mark,
    pub via:Vec<Input>,
}

#[derive(Clone,Debug,Default)]
pub(crate) struct Picture {
    pub returns:Vec<Return>,
    pub columns:Vec<Shown>,
    pub arrows:Vec<Arrow>,
    pub hidden:hide::Counts,
}

#[derive(Clone,Debug)]
pub(crate) struct Return { pub row:usize,pub early:bool,pub mark:Mark }

pub(crate) struct Plan {
    pub graph:l::Graph,
    pub slots:Vec<Slot>,
    pub ledger:Ledger<Visible>,
    pub hidden:hide::Hidden,
    pins:Vec<Vec<(Point,Reason)>>,
    pub(super) intervals:Vec<Vec<Interval>>,
    column:Vec<Option<usize>>,
}

fn state(i:&Interval, waiting:bool) -> l::State {
    let a = &i.state;
    let v = a.value;
    if !v.stored { return l::State::NOTHING; }
    if v.absent && !v.present {
        return if !a.lost.is_empty() { l::State::of("moved") }
            else if waiting && !v.ever { l::State::of("soon") }
            else { l::State::NOTHING };
    }
    if !v.present { return l::State::NOTHING; }
    if !a.blocked.is_empty() { return l::State::of("barred"); }
    l::State::of(match (v.partial,v.absent,i.mode) {
        (true,_,Some(Mode::Exclusive)) => "partly+mut",
        (true,_,Some(_)) => "partly+shared",
        (true,_,_) => "partly",
        (_,true,Some(Mode::Exclusive)) => "maybe+mut",
        (_,true,Some(_)) => "maybe+shared",
        (_,true,_) => "maybe",
        (_,_,Some(Mode::Exclusive)) => "own+mut",
        (_,_,Some(_)) => "own+shared",
        _ => "own",
    })
}

/// A field has its own column. A dereference or an indexed element
/// stands on the reference or collection through which it is reached.
/// Captures have a named root inside the closure environment.
pub(super) fn owner(t:&Table,mut s:Slot) -> Slot {
    loop {
        let v=&t.vars[s];
        if v.field || v.captured==Some(s) {return s;}
        let Some(parent)=v.parent else {return s;};
        s=parent;
    }
}

pub(crate) fn family(t:&Table,s:Slot) -> Slot {
    let v=&t.vars[s];
    v.captured.unwrap_or_else(||v.root())
}

fn graph(t:&Table) -> l::Graph {
    let mut g = l::Graph { body:t.def.index.as_u32() as usize, name:t.name.clone(),
        tails:t.source.tails.clone(), ..Default::default() };
    for (n,site) in t.source.sites.iter().enumerate() {
        let kind = match site.position {
            Position::Code => Kind::Code,
            Position::ScopeEnd => Kind::ScopeEnd,
            Position::Meet => Kind::Meet,
            Position::Silent => Kind::Silent,
        };
        let row = site.row.clamp(t.source.first.max(1),t.source.last.max(1));
        g.nodes.push(l::Node { row,loop_end:site.loop_end,kind,label:format!("{:?}",t.graph.at(n)) });
        if site.jump.is_some() { g.jumps.push(n); }
    }
    g.source = (t.source.first.max(1)..=t.source.last.max(1)).map(|r|(r,r,String::new())).collect();
    g.start = g.nodes.len();
    g.nodes.push(l::Node { row:t.source.first.max(1),loop_end:0,kind:Kind::Code,label:"entry".into() });
    g.edges = t.graph.edges.iter().map(|e| (e.from,e.to,e.again)).collect();
    g.edges.push((g.start,0,false));
    g.dead = vec![false;g.edges.len()];
    g
}

pub(crate) fn project(t:&Table) -> Plan {
    let (ledger,hidden) = events::collect(t).check(t).split(t);
    let mut slots = BTreeSet::new();
    for e in &ledger.entries {
        for p in e.pins() {
            let s = owner(t,p.slot);
            let env = t.vars[s].storage==Storage::Capture && t.vars[s].parent.is_none();
            if t.vars[s].storage!=Storage::Return && !(env && p.tag=="param") {
                slots.insert(family(t,s));
                slots.insert(s);
            }
        }
    }
    let mut slots: Vec<_> = slots.into_iter().collect();
    slots.sort_by_key(|&s| {
        let parent=family(t,s);
        let root=&t.vars[parent];
        (root.row,root.span.lo(),parent,s!=parent,s)
    });
    crate::bound_cells(slots.len(),t.steps.len());
    let mut ids = BTreeMap::new();
    let mut intervals = Vec::new();
    let mut g = graph(t);
    for (c,&s) in slots.iter().enumerate() {
        ids.insert(s,c);
        let v = &t.vars[s];
        let on = t.intervals(s);
        let waiting=t.source.bindings.get(&s).is_some_and(|b| b.uninitialized);
        let mut states:Vec<_> = on.iter().map(|i|state(i,waiting)).collect();
        let mut idle=BTreeSet::new();
        if v.ty.reference.is_some() {
            for (e,i) in on.iter().enumerate() {
                if states[e]!=l::State::NOTHING && !i.needed {
                    states[e]=l::State::NOTHING;
                    idle.insert(e);
                }
            }
        }
        let given = matches!(v.storage,Storage::Argument|Storage::Static|Storage::Capture);
        let enters = if given { l::State::of("own") } else { l::State::NOTHING };
        states.push(enters);
        let reference = match v.ty.reference { Some(How::Shared)=>"ref",Some(How::Mutable)=>"mut",_=>"own" };
        let name = if v.temporary() { format!("temporary L{}",v.row) } else { v.label.clone() };
        g.columns.push(l::Column { name,hash:(c+1) as u64,places:format!("_{}",s),reference:reference.into(),
            needs_drop:v.ty.needs_drop,writable:v.writable,enters,given,states,
            idle,marks:vec![] });
        intervals.push(on);
    }
    let column:Vec<_> = (0..t.vars.len()).map(|s| ids.get(&owner(t,s)).copied()).collect();
    let mut pins = vec![vec![];slots.len()];
    for e in &ledger.entries {
        for p in e.pins() {
            if let Some(c) = column[p.slot] {
                let node = if p.tag=="param" { g.start } else { p.at };
                let tag = if p.tag=="move" && p.slot!=slots[c] { "part" } else { p.tag };
                g.columns[c].marks.push(l::Mark { node,what:tag.into(),exit:None });
                pins[c].push((p.at,p.why.clone()));
            }
        }
    }
    Plan { graph:g,slots,ledger,hidden,pins,intervals,column }
}

#[derive(Debug,Serialize)]
pub(crate) struct MissingEndpoint { pub key:Key, pub tip:Tip }

impl Plan {
    fn boundary(&self,t:&Table,c:usize,p:&l::Piece,e:Way) -> Line {
        let s = self.slots[c];
        let v = &t.vars[s];
        let (n,way,status)=if e<t.graph.edges.len() {
            let at=t.graph.edges[e].to;
            // An arm entering a join is still on its own edge. A
            // stretch representing all the predecessors has the
            // compiler's answer at their common destination.
            let inputs=&t.graph.nodes[at].before;
            let joined=inputs.len()>1 && inputs.iter().all(|q|p.edges.contains(q));
            if joined {
                let i=t.entering(s,e,&self.intervals[c]);
                (at,None,explain::edge(t,s,At::Before(at),&i))
            } else {
                (at,Some(e),explain::edge(t,s,At::Along(e),&self.intervals[c][e]))
            }
        } else {
            (0,None,Status::Held {what:v.name.clone(),owns:v.ty.needs_drop,noun:explain::noun(v)})
        };
        let mut site=Evidence::new(t,Key::Line(s,e),n,way);
        if e>=t.graph.edges.len() {site.row=t.source.first; site.arms.clear();}
        Line {site,stretch:Stretch::Here(status)}
    }

    fn piece(&self,t:&Table,c:usize,d:&l::Drawn,p:&l::Piece,a:usize,b:usize) -> Line {
        let e=d.leaves.entering(p,a,b);
        if l::waits(d,p.from,a,b) {
            let site=Evidence::new(t,Key::Line(self.slots[c],e),
                t.graph.edges.get(e).map_or(0,|x|x.to),(e<t.graph.edges.len()).then_some(e));
            Line {site,stretch:Stretch::Elsewhere}
        } else {self.boundary(t,c,p,e)}
    }

    fn junction(&self,t:&Table,c:usize,d:&l::Drawn,dot:&l::Dot) -> Option<Reason> {
        let (into,out):(Vec<_>,Vec<_>)=d.pieces.iter().filter(|p|p.from==dot.node||p.to==dot.node)
            .partition(|p|p.to==dot.node);
        let (change,p,above)=match (&into[..],&out[..]) {
            ([],[])=>return None,
            ([],[p,..])=>(Change::Start,*p,false),
            ([p,..],[])=>(Change::End,*p,true),
            ([p],[q]) if p.state==q.state && p.lane==q.lane => return None,
            ([_],[q])=>(Change::State,*q,false),
            ([p],[_,_,..])=>(Change::Fork,*p,true),
            ([_,_,..],[p,..])=>(Change::Join,*p,false),
        };
        let spans=stretches(d,p);
        let &(a,b)=if above {spans.last()} else {spans.first()}?;
        let edge=d.leaves.entering(p,a,b);
        let mut line=self.boundary(t,c,p,edge);
        line.site.fact=Key::Junction {slot:self.slots[c],node:dot.node,change};
        line.site.row=dot.row;
        Some(Reason {site:line.site,data:Fact::State(line.stretch)})
    }

    fn shown(&self,t:&Table,c:usize,mut d:l::Drawn) -> Shown {
        let s=self.slots[c];
        let mut site=Evidence::new(t,Key::Header(s),0,None);
        site.row=t.vars[s].row;
        site.arms.clear();
        let header=Mark {causes:explain::header(t,s).into_iter().map(|rule|
            Reason {site:site.clone(),data:Fact::Rule(rule)}).collect()};
        let mut dots=Vec::new();
        let mut kept=vec![];
        for dot in &d.dots {
            let mut mark=Mark::default();
            for &m in &dot.marks {
                let mut reason=self.pins[c][m].1.clone();
                if let Fact::Event {when,..}=&mut reason.data { *when=t.source.case(&reason.site.arms,dot.row); }
                mark.add(reason);
            }
            if dot.marks.is_empty() {
                let Some(change)=self.junction(t,c,&d,dot) else {continue};
                mark.add(change);
            }
            kept.push(dot.clone());
            mark.causes.sort_by_key(|r| match &r.data {
                Fact::Event {what:Event::Leaves {..},..} => 1,
                Fact::Event {what:Event::Destruction(_),..} => 2,
                _=>0,
            });
            dots.push(mark);
        }
        d.dots=kept;
        let lines=d.pieces.iter().map(|p|
            stretches(&d,p).into_iter().map(|(a,b)|self.piece(t,c,&d,p,a,b)).collect()
        ).collect();
        Shown {slot:s,header,drawn:d,dots,lines}
    }

    pub fn draw(&self,t:&Table) -> Result<Picture,MissingEndpoint> {
        let columns:Vec<_>=l::draw(&self.graph).into_iter().enumerate().map(|(c,d)|self.shown(t,c,d)).collect();
        let mut points=BTreeMap::new();
        for (c,col) in columns.iter().enumerate() {
            for (d,dot) in col.drawn.dots.iter().enumerate() {
                for &m in &dot.marks {
                    let (at,_)=&self.pins[c][m];
                    points.insert((c,*at),End::Dot(c,d));
                }
            }
        }
        let resolve=|key,tip| match tip {
            Tip::Column(s,n) => self.column[s].and_then(|c|points.get(&(c,n)).copied()).ok_or(MissingEndpoint {key,tip}),
            Tip::Call(n) => Ok(End::Call(n)),
            Tip::Caller => Ok(End::Caller),
        };
        let mut arrows=Vec::<Arrow>::new();
        let mut backs=BTreeMap::<(End,End,bool),usize>::new();
        for directed in &self.ledger.arrows {
                let fact=directed.reason();
                let what=directed.what;
                let (&a,&b)=directed.transfer.ends();
                let (from,to)=(resolve(fact.fact,a)?,resolve(fact.fact,b)?);
                if let What::Back {mutable}=what {
                    let k=*backs.entry((from,to,mutable)).or_insert(arrows.len());
                    if let Some(previous)=arrows.get_mut(k) {
                        previous.mark.add(fact.clone());
                        continue;
                    }
                }
                let via=match fact.fact {
                    Key::Access(i)=>t.routes.paths.get(&i).map(|r|r.via.clone()).unwrap_or_default(),
                    _=>vec![],
                };
                arrows.push(Arrow {from,to,what,at:fact.at,via,mark:Mark {causes:vec![fact.clone()]}});
        }
        let returns=self.ledger.entries.iter().flat_map(|e|e.pins())
            .filter(|p|p.slot==0 && p.tag=="init").map(|p|Return {
                row:p.why.row,early:t.source.sites[p.why.at].jump==Some(Jump::Residual),
                mark:Mark {causes:vec![p.why.clone()]},
            }).collect();
        Ok(Picture {columns,arrows,returns,hidden:self.hidden.counts.clone()})
    }
}
