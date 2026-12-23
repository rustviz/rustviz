//! The projection to rows takes mark identifiers along with each
//! contraction. It does not match events by row, name or kind.
use super::graph_lines::{lines as l, rows::Kind, strokes::stretches};
use super::{explain,events,hide,ledger::*};
use crate::checker::*;
use rustviz_words::{Claim,How,Text};
use serde::Serialize;
use std::collections::{BTreeMap,BTreeSet};

#[derive(Clone,Debug,Default,Serialize)]
pub(crate) struct Mark {
    pub causes: Vec<Reason>,
}
impl Mark {
    pub(crate) fn text(&self) -> Text {
        let mut out = vec![];
        let mut groups:Vec<Text>=vec![];
        for reason in &self.causes {
            for sentence in &reason.text {
                if let Some(group) = groups.iter_mut().find(|g|g[0].when==sentence.when) {
                    if !group.contains(sentence) { group.push(sentence.clone()); }
                } else { groups.push(vec![sentence.clone()]); }
            }
        }
        for group in groups { out.extend(group); }
        out
    }
    /// If all incident edges support the very same state, its
    /// condition is the common enclosing source arm. Only a distinct
    /// restriction on a shared row needs its own condition.
    fn conditions(&mut self,t:&Table,row:usize) {
        let mut common=self.causes.first().map(|r|r.arms.clone()).unwrap_or_default();
        let same=self.causes.windows(2).all(|p|
            p[0].text.iter().map(|s|&s.claim).eq(p[1].text.iter().map(|s|&s.claim)));
        if same {
            for r in &self.causes { common.retain(|a|r.arms.contains(a)); }
        }
        for r in &mut self.causes {
            let case=t.source.case(if same { &common } else { &r.arms },row);
            for s in &mut r.text { s.when=case.clone(); }
        }
    }
    fn add(&mut self, reason:Reason) {
        if !self.causes.contains(&reason) { self.causes.push(reason); }
    }
}

#[derive(Clone,Debug)]
pub(crate) struct Shown {
    pub slot:Slot,
    pub header:Mark,
    pub drawn:l::Drawn,
    pub lines:Vec<Vec<Mark>>,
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
    pub columns:Vec<Shown>,
    pub arrows:Vec<Arrow>,
    pub hidden:hide::Counts,
    pub unpaired:Vec<Fact>,
}

pub(crate) struct Plan {
    pub graph:l::Graph,
    pub slots:Vec<Slot>,
    pub ledger:Ledger,
    pub hidden:hide::Counts,
    pins:Vec<Vec<(usize,usize)>>,
    intervals:Vec<Vec<Interval>>,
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

/// A binding, a static or a debug capture owns the column. Projections
/// still name the full place in their reasons.
fn owner(t:&Table,s:Slot) -> Slot {
    let v = &t.vars[s];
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
    let mut ledger = events::collect(t);
    ledger.check(t);
    let hidden = hide::apply(t,&mut ledger);
    let mut slots = BTreeSet::new();
    for e in ledger.entries.iter().filter(|e| e.hidden.is_none()) {
        for p in &e.pins {
            let s = owner(t,p.slot);
            let env = t.vars[s].storage==Storage::Capture && t.vars[s].parent.is_none();
            if t.vars[s].storage!=Storage::Return && !(env && p.tag=="param") { slots.insert(s); }
        }
    }
    let mut slots: Vec<_> = slots.into_iter().collect();
    slots.sort_by_key(|&s| (t.vars[s].row,t.vars[s].span.lo(),s));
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
        let given = matches!(v.storage,Storage::Argument|Storage::Static|Storage::Capture);
        let enters = if given { l::State::of("own") } else { l::State::NOTHING };
        states.push(enters);
        let reference = match v.ty.reference { Some(How::Shared)=>"ref",Some(How::Mutable)=>"mut",_=>"own" };
        let name = if v.temporary() { format!("temporary L{}",v.row) } else { v.label.clone() };
        g.columns.push(l::Column { name,hash:(c+1) as u64,places:format!("_{}",s),reference:reference.into(),
            needs_drop:v.ty.needs_drop,writable:v.writable,enters,given,states,
            idle:BTreeSet::new(),marks:vec![] });
        intervals.push(on);
    }
    let column:Vec<_> = (0..t.vars.len()).map(|s| ids.get(&owner(t,s)).copied()).collect();
    let mut pins = vec![vec![];slots.len()];
    for (id,e) in ledger.entries.iter().enumerate().filter(|(_,e)| e.hidden.is_none()) {
        for (k,p) in e.pins.iter().enumerate() {
            if let Some(c) = column[p.slot] {
                let node = if p.tag=="param" { g.start } else { p.why.at };
                let tag = if p.tag=="move" && p.slot!=slots[c] { "part" } else { p.tag };
                g.columns[c].marks.push(l::Mark { node,what:tag.into(),exit:None });
                pins[c].push((id,k));
            }
        }
    }
    Plan { graph:g,slots,ledger,hidden,pins,intervals,column }
}

impl Plan {
    fn boundary(&self,t:&Table,c:usize,e:Way) -> Reason {
        let s = self.slots[c];
        let v = &t.vars[s];
        let (n,way,claims) = if let Some(i) = self.intervals[c].get(e) {
            let edge = t.graph.edges[e];
            (edge.from,Some(e),explain::edge(t,s,e,i))
        } else {
            (0,None,vec![Claim::Holds { what:v.name.clone(),owns:!v.ty.copy && v.ty.reference.is_none(),noun:explain::noun(v) }])
        };
        let mut r = Reason::new(t,Fact::Line(s,e),n,way);
        if way.is_none() { r.row=t.source.first; r.arms.clear(); }
        for claim in claims { r.say(t,claim); }
        r
    }

    fn piece(&self,t:&Table,c:usize,d:&l::Drawn,p:&l::Piece,a:usize,b:usize) -> Mark {
        let mut mark = Mark::default();
        let s = self.slots[c];
        // The edges have been carried through contraction. The cut
        // consists of those leaving this stretch's upper boundary.
        let cut: Vec<_> = p.edges.iter().copied().filter(|&e| d.leaves.get(e).contains(&a)).collect();
        let edges = if cut.is_empty() { p.edges.iter().copied().collect() } else { cut };
        for e in edges {
            let mut r = self.boundary(t,c,e);
            if l::waits(d,p.from,a,b) || (p.state==l::NOTHING && e<t.graph.edges.len() &&
                !self.intervals[c][e].state.value.stored) {
                r.text = vec![Claim::OtherPathBeside.into()];
            }
            mark.add(r);
        }
        mark.conditions(t,a);
        assert!(!mark.causes.is_empty(),"unidentified stroke for {} place {s} at {a}..{b}",t.name);
        mark
    }

    fn shown(&self,t:&Table,c:usize,d:l::Drawn) -> Shown {
        let s = self.slots[c];
        let mut header = Reason::new(t,Fact::Header(s),0,None);
        header.row=t.vars[s].row;
        header.arms.clear();
        for claim in explain::header(t,s) { header.say(t,claim); }
        let mut dots = Vec::new();
        for dot in &d.dots {
            let mut mark=Mark::default();
            for &m in &dot.marks {
                let (id,k) = self.pins[c][m];
                mark.add(self.ledger.entries[id].pins[k].why.clone());
            }
            // A fork or meeting of paths with no action shows the
            // states incident on it, using the edges of its own node.
            if dot.marks.is_empty() {
                let outgoing = dot.nodes.iter().filter_map(|&n| t.graph.nodes.get(n))
                    .flat_map(|q| &q.after).copied().filter(|&e| !dot.nodes.contains(&t.graph.edges[e].to));
                let incoming = dot.nodes.iter().filter_map(|&n| t.graph.nodes.get(n))
                    .flat_map(|q| &q.before).copied().filter(|&e| !dot.nodes.contains(&t.graph.edges[e].from));
                let mut out = outgoing.peekable();
                if out.peek().is_some() {
                    for e in out { mark.add(self.boundary(t,c,e)); }
                } else {
                    for e in incoming { mark.add(self.boundary(t,c,e)); }
                }
            }
            if dot.marks.is_empty() { mark.conditions(t,dot.row); }
            mark.causes.sort_by_key(|r| match r.text.first().map(|s| &s.claim) {
                Some(Claim::OutOfScope { .. }) => 1,
                Some(Claim::ItsDropped { .. }|Claim::DroppedIfThere|Claim::ItMovedOut { .. }) => 2,
                _ => 0,
            });
            dots.push(mark);
        }
        let lines = d.pieces.iter().map(|p|
            stretches(&d,p).into_iter().map(|(a,b)| self.piece(t,c,&d,p,a,b)).collect()
        ).collect();
        Shown { slot:s,header:Mark { causes:vec![header] },drawn:d,dots,lines }
    }

    pub fn draw(&self,t:&Table) -> Picture {
        let columns:Vec<_> = l::draw(&self.graph).into_iter().enumerate().map(|(c,d)| self.shown(t,c,d)).collect();
        let mut points = BTreeMap::new();
        for (c,col) in columns.iter().enumerate() {
            for (d,dot) in col.drawn.dots.iter().enumerate() {
                for &m in &dot.marks {
                    let (id,k)=self.pins[c][m];
                    let p = &self.ledger.entries[id].pins[k];
                    points.insert((c,p.why.at),End::Dot(c,d));
                }
            }
        }
        let resolve = |tip| match tip {
            Tip::Column(s,n) => self.column[s].and_then(|c| points.get(&(c,n)).copied()),
            Tip::Call(n) => Some(End::Call(n)),
            Tip::Caller => Some(End::Caller),
        };
        let mut arrows = Vec::new();
        let mut unpaired = Vec::new();
        for e in self.ledger.entries.iter().filter(|e| e.hidden.is_none()) {
            let Some(a)=&e.link else { continue };
            if let (Some(from),Some(to)) = (resolve(a.from),resolve(a.to)) {
                if from!=to {
                    arrows.push(Arrow { from,to,what:a.what,at:a.why.at,via:a.via.clone(),mark:Mark { causes:vec![a.why.clone()] } });
                }
            } else { unpaired.push(e.fact); }
        }
        Picture { columns,arrows,hidden:self.hidden.clone(),unpaired }
    }
}
