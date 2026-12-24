//! The projection to rows takes mark identifiers along with each
//! contraction. It does not match events by row, name or kind.
use super::graph_lines::{lines as l, rows::Kind, strokes::stretches};
use super::{explain,events,hide,ledger::*,ways::Occurrences};
use crate::checker::*;
use rustviz_page::rows::ModelRow;
use rustviz_words::{Lending,Caption,Event,Fact,How,Stretch};
use serde::Serialize;
use std::collections::{BTreeMap,BTreeSet};

/// This is the next gap's own limit. Its identity stays separate
/// from the event that ended a loan on the way to that gap.
#[derive(Clone,Debug,PartialEq,Eq,Serialize)]
pub(crate) struct Following {
    pub slot: Slot,
    pub gaps: BTreeSet<At>,
    pub limit: Lending,
}

#[derive(Clone,Debug,Default,Serialize)]
pub(crate) struct Mark {
    pub causes: Vec<Reason>,
    #[serde(skip_serializing_if="BTreeMap::is_empty")]
    pub following: BTreeMap<usize,Following>,
    #[serde(skip_serializing_if="BTreeSet::is_empty")]
    pub omitted: BTreeSet<Key>,
}
impl Mark {
    pub(crate) fn text(&self) -> Caption {
        Self::together(std::iter::once(self))
    }
    pub(crate) fn together<'a>(parts:impl Iterator<Item=&'a Self>)->Caption {
        rustviz_words::with_limits(parts.flat_map(|m|m.causes.iter().filter(|r|!m.omitted.contains(&r.fact) && hide::explanation(r)).map(move |r| {
            let limit=match r.fact {
                Key::End(i)=>m.following.get(&i).map(|f|&f.limit),
                _=>None,
            };
            (&r.data,limit)
        })))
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
    pub fn point(&self)->At {
        let Key::Line(_,at)=self.site.fact else {unreachable!("line key required")};
        at
    }
    pub fn mark(&self)->Mark {
        Mark { causes:vec![Reason {site:self.site.clone(),data:Fact::State(self.stretch.clone())}],..Default::default() }
    }
}

#[derive(Clone,Debug)]
pub(crate) struct Shown {
    pub slot:Slot,
    pub header:Mark,
    pub drawn:l::Drawn,
    pub lines:Vec<Vec<Line>>,
    pub strand:Vec<super::strands::Section>,
    pub dots:Vec<Mark>,
}

#[derive(Clone,Copy,Debug,PartialEq,Eq,PartialOrd,Ord,Serialize)]
pub(crate) enum End { Dot(usize,usize),Call(Point),Caller,Expression {row:usize,early:bool} }

#[derive(Clone,Debug,Serialize)]
pub(crate) struct Arrow {
    pub from:End,
    pub to:End,
    pub what:What,
    pub at:Point,
    pub mark:Mark,
    /// One complete route per cause, in the same order. A loan
    /// ending has no chain of move or copy operands.
    pub via:Vec<Vec<Input>>,
}

#[derive(Clone,Debug,Default)]
pub(crate) struct Picture {
    pub columns:Vec<Shown>,
    pub arrows:Vec<Arrow>,
    pub hidden:hide::Counts,
    pub(super) caller:BTreeMap<usize,Vec<l::Visit>>,
}

#[derive(Clone)]
pub(super) struct GapAnswer {
    pub status:rustviz_words::State,
    ink:l::State,
    pub loans:Vec<usize>,
}

pub(crate) struct Plan {
    pub graph:l::Graph,
    pub slots:Vec<Slot>,
    pub ledger:Ledger<Visible>,
    pub hidden:hide::Hidden,
    pub(super) pins:Vec<Vec<Reason>>,
    pub(super) intervals:Vec<Vec<Interval>>,
    pub(super) column:Vec<Option<usize>>,
    pub(super) gaps:std::cell::RefCell<BTreeMap<(usize,At,ModelRow),GapAnswer>>,
}

fn state(i:&Interval, waiting:bool) -> l::State { paint(i,waiting,i.mode()) }
fn paint(i:&Interval, waiting:bool,restriction:Option<Mode>) -> l::State {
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
    l::State::of(match (v.partial,v.absent,restriction) {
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
        if let Some(bound)=v.written {s=bound;continue;}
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
    for (n,row,position,loop_end,jumps) in t.source.graph_rows() {
        let kind = match position {
            Position::Code => Kind::Code,
            Position::ScopeEnd => Kind::ScopeEnd,
            Position::Meet => Kind::Meet,
            Position::Silent => Kind::Silent,
        };
        g.nodes.push(l::Node { row,loop_end,kind,label:format!("{:?}",t.graph.at(n)) });
        if jumps { g.jumps.push(n); }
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
    let requests:Vec<_>=ledger.pins().collect();
    for p in &requests {
        let s = owner(t,p.slot);
        let env = t.vars[s].storage==Storage::Capture && t.vars[s].parent.is_none();
        if t.vars[s].storage!=Storage::Return && !(env && p.tag=="param") {
            slots.insert(family(t,s));
            slots.insert(s);
        }
    }
    let mut slots: Vec<_> = slots.into_iter().collect();
    slots.sort_by_key(|&s| {
        let parent=family(t,s);
        let root=&t.vars[parent];
        (t.source.order(root),parent,s!=parent,s)
    });
    crate::checker::budget::bound_cells(slots.len(),t.steps.len());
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
        let name=v.name.text.clone();
        g.columns.push(l::Column { name,hash:(c+1) as u64,places:format!("_{}",s),reference:reference.into(),
            visible_from:t.source.visible_from(v),
            needs_drop:v.ty.needs_drop,writable:v.writable,enters,given,states,
            idle,marks:vec![] });
        intervals.push(on);
    }
    let column:Vec<_> = (0..t.vars.len()).map(|s| ids.get(&owner(t,s)).copied()).collect();
    let mut pins = vec![vec![];slots.len()];
    for p in requests {
        if let Some(c) = column[p.slot] {
            let node = match (p.why.fact,p.why.way) {
                (Key::Entry(_),_) => g.start,
                (_,Some(way)) => *g.cuts.entry(way).or_insert_with(|| {
                    let here=g.nodes.len();
                    g.nodes.push(l::Node {row:p.why.row,loop_end:0,kind:Kind::Meet,
                        label:format!("edge {way}")});
                    here
                }),
                _=>p.at,
            };
            let tag = if p.tag=="move" && p.slot!=slots[c] { "part" } else { p.tag };
            let exit=match p.why.fact {
                Key::Cleanup(i)=>l::Occurs::Only(t.cleanup[i].jump),
                _=>l::Occurs::Every,
            };
            g.columns[c].marks.push(l::Mark { node,what:tag.into(),exit });
            pins[c].push(p.why.clone());
        }
    }
    Plan { graph:g,slots,ledger,hidden,pins,intervals,column,gaps:Default::default() }
}

#[derive(Debug,Serialize)]
pub(crate) struct MissingEndpoint { pub key:Key, pub tip:Tip }

impl Plan {
    /// In the interior of an expression the geometric piece carries
    /// its own edge. A piece representing every entrance to a join
    /// carries the state at that point instead.
    fn on_piece(t:&Table,p:&l::Piece,e:Way) -> At {
        let Some(q)=t.graph.edges.get(e) else { return At::Before(0); };
        let inputs=&t.graph.nodes[q.to].before;
        if inputs.len()>1 && inputs.iter().all(|k|p.edges.contains(k)) {
            At::Before(q.to)
        } else {At::Along(e)}
    }

    fn boundary(&self,t:&Table,ways:&Occurrences,c:usize,at:At,row:usize,wait:bool,span:Option<(usize,usize)>) -> (Line,l::Ink) {
        let s=self.slots[c];
        let (n,way)=(at.point(&t.graph),at.way());
        let site=Evidence::new(t,Key::Line(s,at),n,way);
        if wait {return (Line {site,stretch:Stretch::Elsewhere},l::Ink::Wait)}
        if let Some((above,below))=span {
            return (Line {site,stretch:Stretch::Inside{above,below}},l::Ink::Here(l::State::of("own")));
        }
        let GapAnswer {status,ink,..}=self.gap(t,ways,c,at,row);
        (Line {site,stretch:Stretch::Here(status)},l::Ink::Here(ink))
    }

    /// Lines and ends refer to a single result at each written
    /// position, including gaps between statements on the same row.
    fn gap(&self,t:&Table,ways:&Occurrences,c:usize,at:At,row:usize)->GapAnswer {
        self.gaps.borrow_mut().entry((c,at,ModelRow(row))).or_insert_with(|| {
            let s=self.slots[c];
            let interval=t.interval(s,at,&self.intervals[c]);
            let waiting=t.source.bindings.get(&s).is_some_and(|b| b.uninitialized);
            GapAnswer {status:explain::edge(t,s,at,ways.deadline(t,ModelRow(row),&interval),&interval),ink:state(&interval,waiting),
                loans:interval.group(t).map(|l|l.loan).collect()}
        }).clone()
    }

    fn following(&self,t:&Table,ways:&Occurrences,i:usize,row:usize)->Option<Following> {
        let r=&t.relations.ends[i];
        let s=t.borrows[r.loan].place;
        let c=self.column[s]?;
        let gaps=t.source.following(r.edge?);
        let ongoing=&t.limits.ends[i].continuing;
        let mut states=gaps.iter().map(|&at|self.gap(t,ways,c,at,row));
        let next=states.next()?;
        // If the edge forks again before any statement, no one
        // successor can supply the answer for the other successors.
        let carries=|a:&GapAnswer|a.loans.iter().all(|id|ongoing.contains(id));
        let mut same=carries(&next);
        for other in states {same &= other.status==next.status && carries(&other);}
        if !same {return None;}
        let rustviz_words::State::Lent(limit)=next.status else {return None};
        let here=t.vars[s].name.place.as_ref()?;
        if limit.loan.what().place.as_ref()!=Some(here) {return None;}
        Some(Following {slot:self.slots[c],gaps:gaps.clone(),limit})
    }

    fn after_join(&self,t:&Table,i:usize,row:usize,ways:&Occurrences)->Option<Following> {
        let &at=ways.joined.get(&i)?;
        let loan=t.relations.ends[i].loan;
        let s=t.borrows[loan].place;
        let c=self.column[s]?;
        let gap=self.gap(t,ways,c,at,row);
        let rustviz_words::State::Lent(limit)=gap.status else {return None};
        if limit.loan.what().place.as_ref()!=Some(t.vars[s].name.place.as_ref()?) {return None;}
        Some(Following {slot:self.slots[c],gaps:BTreeSet::from([at]),limit})
    }

    fn add(&self,t:&Table,ways:&Occurrences,row:usize,mark:&mut Mark,reason:Reason) {
        if matches!(reason.data,Fact::Event {may:true,what:Event::Destruction(
            rustviz_words::Destruction::Old{..}),..}) && !ways.replacement.contains_key(&(reason.fact,reason.jump)) {
            mark.omitted.insert(reason.fact);
        }
        if let Key::End(i)=reason.fact {
            let after=if matches!(reason.data,Fact::Event {may:true,..}) {
                self.after_join(t,i,row,ways)
            } else {self.following(t,ways,i,row)};
            if let Some(after)=after {mark.following.insert(i,after);}
        }
        mark.add(reason);
    }

    /// A source gap belongs to the instruction that would follow an
    /// insertion there, even when contraction removed that instruction.
    /// Split only where this point changes. Waiting spans survive the
    /// split. Of two lanes at the same height, the one through that
    /// point is active and its sibling waits.
    fn lines(&self,t:&Table,ways:&Occurrences,c:usize,d:&mut l::Drawn) -> Vec<Vec<Line>> {
        let s=self.slots[c];
        let mut through=BTreeSet::new();
        let mut spans=Vec::new();
        for p in &d.pieces {
            let mut parts=Vec::new();
            for (a,b) in stretches(d,p) {
                let e=d.leaves.entering(p,a,b);
                let own=Self::on_piece(t,p,e);
                let wait=l::waits(d,p.from,a,b);
                if wait || a>=b {
                    parts.push((a,b,own,if wait {Opening::Away} else {Opening::Inside}));
                    continue;
                }
                let mut start=a;
                let mut cut=Opening::Inside;
                for r in a+1..=b {
                    let here=match t.source.ops.opening(&t.graph,r,&p.edges) {
                        Opening::Here(at,_) if !t.flow.value(&t.graph,s,at).stored=>Opening::Away,
                        other=>other,
                    };
                    if r>a+1 && cut!=here {
                        parts.push((start,r-1,own,cut));
                        start=r-1;
                    }
                    cut=here;
                    if matches!(here,Opening::Here(_,true)) {through.insert(r);}
                }
                parts.push((start,b,own,cut));
            }
            spans.push(parts);
        }
        let mut lines=Vec::new();
        for (p,parts) in d.pieces.iter_mut().zip(spans) {
            let (text,ink)=parts.into_iter().map(|(a,b,own,cut)| {
                p.rows.extend([a,b]);
                match cut {
                    Opening::Inside=>self.boundary(t,ways,c,own,a,false,Some((a,b))),
                    Opening::Here(at,on) if on || through.range(a+1..=b).next().is_none()=>
                        self.boundary(t,ways,c,at,a,false,None),
                    _=>self.boundary(t,ways,c,own,a,true,None),
                }
            }).unzip();
            d.ink.push(ink);
            lines.push(text);
        }
        lines
    }

    fn shown(&self,t:&Table,ways:&Occurrences,c:usize,mut d:l::Drawn) -> Shown {
        let s=self.slots[c];
        let mut site=Evidence::new(t,Key::Header(s),0,None);
        site.row=t.source.heading(&t.vars[s]);
        site.arms.clear();
        let header=Mark {causes:explain::header(t,s).into_iter().map(|rule|
            Reason {site:site.clone(),data:Fact::Rule(rule)}).collect(),..Default::default()};
        let mut dots=Vec::new();
        for dot in &d.dots {
            let mut mark=Mark::default();
            for &(m,jump) in &dot.marks {
                self.add(t,ways,dot.row,&mut mark,ways.place(t,self.pins[c][m].clone(),dot.row,jump));
            }
            mark.causes.sort_by_key(|r| {
                if let Some(&(id,after))=ways.replacement.get(&(r.fact,r.jump)) {return (0,id,after);}
                let rank=match &r.data {
                    Fact::Event {what:Event::Leaves {..},..} => 2,
                    Fact::Event {what:Event::Destruction(_),..} => 3,
                    _=>1,
                };
                (rank,0,false)
            });
            dots.push(mark);
        }
        let lines=self.lines(t,ways,c,&mut d);
        let strand=super::strands::sections(t,s,&d,&lines);
        Shown {slot:s,header,drawn:d,dots,lines,strand}
    }

    pub(super) fn returns(&self)->Vec<Reason> {
        self.ledger.arrows.iter().filter(|a|matches!(&a.transfer,rustviz_words::Passage::Result {to,..}
            if to.at==Tip::Caller)).map(Directed::reason).collect()
    }

    pub fn draw(&self,t:&Table) -> Result<Picture,MissingEndpoint> {
        let results=self.returns();
        let (drawn,caller)=l::draw(&self.graph,&results.iter().map(|r|r.at).collect::<Vec<_>>());
        let mut ways=Occurrences::default();
        for (c,d) in drawn.iter().enumerate() {
            for dot in &d.dots {
                for &(pin,_) in &dot.marks {
                    ways.placed(&self.pins[c][pin],ModelRow(dot.row));
                }
            }
            for (&row,steps) in &d.visits {
                ways.row(t,row,steps,&self.pins[c],Some(&self.graph.columns[c]));
            }
        }
        for (&row,steps) in &caller {ways.row(t,row,steps,&results,None);}
        let columns:Vec<_>=drawn.into_iter().enumerate().map(|(c,d)|self.shown(t,&ways,c,d)).collect();
        let mut points=BTreeMap::new();
        for (c,col) in columns.iter().enumerate() {
            for (d,dot) in col.drawn.dots.iter().enumerate() {
                for &(m,jump) in &dot.marks {
                    let node=self.graph.columns[c].marks[m].node;
                    points.insert((c,node,jump),End::Dot(c,d));
                }
            }
        }
        let resolve=|fact:&Reason,tip| match tip {
            Tip::Column(s,n) => {
                let node=match (fact.fact,fact.way) {
                    (Key::Entry(_),_)=>self.graph.start,
                    (_,Some(e))=>self.graph.cuts[&e],
                    _=>n,
                };
                self.column[s].and_then(|c|points.get(&(c,node,fact.jump)).copied()).ok_or(MissingEndpoint {key:fact.fact,tip})
            }
            Tip::Call(n) => Ok(End::Call(n)),
            Tip::Caller => Ok(End::Caller),
            Tip::Expression => Ok(End::Expression {
                row:fact.row, early:t.source.residual(fact.at),
            }),
        };
        let mut arrows=Vec::<Arrow>::new();
        let mut between=BTreeMap::<(End,End,What),Vec<usize>>::new();
        for directed in &self.ledger.arrows {
            let what=directed.what;
            let (&a,&b)=directed.transfer.ends();
            let visits=ways.transfers.get(&directed.site.fact)
                .ok_or(MissingEndpoint {key:directed.site.fact,tip:a})?;
            for &(row,jump) in visits {
                let fact=ways.place(t,directed.reason(),row,jump);
                let (from,to)=(resolve(&fact,a)?,resolve(&fact,b)?);
                let via=match fact.fact {
                    Key::Access(i)=>t.routes.paths.get(&i).map(|r|r.via.clone()).unwrap_or_default(),
                    _=>vec![],
                };
                let routes=between.entry((from,to,what)).or_default();
                let same=|&i:&usize| {
                    matches!(what,What::Back {..}) ||
                        (matches!((from,to),(End::Dot(..),End::Dot(..))) &&
                         super::ways::same_transfer(t,&arrows[i].mark.causes[0],&fact))
                };
                if let Some(i)=routes.iter().copied().find(same) {
                    let arrow=&mut arrows[i];
                    self.add(t,&ways,row,&mut arrow.mark,fact);
                    arrow.via.push(via);
                    continue;
                }
                routes.push(arrows.len());
                let mut mark=Mark::default();
                let at=fact.at;
                self.add(t,&ways,row,&mut mark,fact);
                arrows.push(Arrow {from,to,what,at,via:vec![via],mark});
            }
        }
        Ok(Picture {columns,arrows,caller,hidden:self.hidden.counts.clone()})
    }
}
