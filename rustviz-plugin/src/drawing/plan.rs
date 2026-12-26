//! The projection to rows takes mark identifiers along with each
//! contraction. It does not match events by row, name or kind.
use super::graph_lines::{lines as l, rows::Kind, strokes::stretches};
use super::{explain,events,hide,ledger::*,ways::Occurrences};
use crate::checker::*;
use rustviz_page::rows::ModelRow;
use rustviz_words::{Event,Fact,How,Stretch};
pub(crate) use rustviz_page::plan::{Arrow,End,Following,Line,Mark,Picture,Section,Shown};
use serde::Serialize;
use std::collections::{BTreeMap,BTreeSet};

/// Like a header, a closure's border explains a declaration. It
/// belongs to this inline body even when source rows overlap.
pub(crate) fn closure_frame(t:&Table)->Result<Option<rustviz_page::plan::Frame>,Incomplete> {
    use rustviz_words::{Rule,ClosureBody,Name};
    let Some(frame)=&t.source.frame else {return Ok(None)};
    let by=match &frame.body {
        ClosureBody::Named(name)=>name.clone(),
        _=>Name::closure(),
    };
    let mut mark=Mark::default();
    let mut add=|key,span,rule| {
        let mut site=evidence(t,key,0,None);
        site.piece=t.source.piece(span,false);
        site.row=frame.first;
        mark.causes.push(Reason {site,data:Fact::Rule(rule)});
    };
    add(Key::Closure,frame.span,Rule::Body(frame.body.clone()));
    for (i,c) in frame.captures.iter().enumerate() {
        if c.subjects.is_empty() {return Err(Incomplete::Capture(i))}
        for (n,(place,span)) in c.subjects.iter().enumerate() {
            add(Key::Capture(i,n),*span,Rule::Capture {by:by.clone(),place:place.clone(),mode:c.mode});
        }
    }
    let label=match &frame.body {
        ClosureBody::Named(c)=>c.text.clone(),
        _=>"closure".into(),
    };
    Ok(Some(rustviz_page::plan::Frame {first:frame.first,last:frame.last,label,mark}))
}

#[derive(Clone)]
pub(super) struct GapAnswer {
    pub status:rustviz_words::State,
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

/// The graph needs to know where lanes meet before it knows which
/// source gaps to label. Only the kind of resource, no text, goes in.
fn state(i:&Interval, waiting:bool) -> l::State {
    if i.state.guard.is_some() {return l::State::of(SHARED);}
    let restriction=i.mode();
    let a = &i.state;
    let v = a.value;
    if !v.stored { return l::State::NOTHING; }
    if v.absent && !v.present {
        return if !a.lost.is_empty() { l::State::of("moved") }
            else if waiting && !v.ever { l::State::of("soon") }
            else { l::State::NOTHING };
    }
    if !v.present { return l::State::NOTHING; }
    l::State::of(match (v.partial,v.absent,restriction) {
        (true,_,Some(Mode::Exclusive)) => "partly+mut",
        (true,_,Some(_)) => "partly+shared",
        (true,_,_) => "partly",
        (_,true,Some(Mode::Exclusive)) => "maybe+mut",
        (_,true,Some(_)) => "maybe+shared",
        (_,true,_) => "maybe",
        (_,_,Some(Mode::Exclusive)) => "own+mut",
        (_,_,Some(_)) => SHARED,
        _ => "own",
    })
}

const SHARED:&str="own+shared";

/// The tooltip and stroke on a written gap share this exact state.
fn ink(status:&rustviz_words::State) -> l::State {
    use rustviz_words::State::*;
    l::State::of(match status {
        Empty {may:rustviz_words::Certainty::Certain,..} => "soon",
        Empty {may:rustviz_words::Certainty::Possible(_),..} => "maybe",
        Moved {whole:Some(_),..} => "partly",
        Moved {may:rustviz_words::Certainty::Possible(_),..} => "maybe",
        Moved {..} => "moved",
        Lent(l) if l.loan.how()==How::Mutable => "own+mut",
        Lent(_) | Reserved {..} | Guard {..} => SHARED,
        Held {..} | Carrier {..} | Reference {..} => "own",
    })
}

/// A field has its own column. A dereference or an indexed element
/// stands on the reference or collection through which it is reached.
/// Captures have a named root inside the closure environment.
pub(super) fn owner(t:&Table,mut s:Slot) -> Slot {
    loop {
        let v=&t.vars[s];
        if let Some(bound)=v.written {s=bound;continue;}
        if v.field || v.static_item() || v.captured==Some(s) || v.storage==Storage::Indirect {return s;}
        let Some(parent)=v.parent else {return s;};
        s=parent;
    }
}

pub(crate) fn family(t:&Table,s:Slot) -> Slot {
    let v=&t.vars[s];
    if v.storage==Storage::Indirect {return s;}
    if v.static_def.is_some() {
        let mut item=s;
        while !t.vars[item].static_item() {
            let Some(parent)=t.vars[item].parent else {return item};
            item=parent;
        }
        return t.vars[item].written.unwrap_or(item);
    }
    v.captured.unwrap_or_else(||v.root())
}

/// A jump or a release belongs to the edge even when its target
/// is shared. A release entering a jump uses that same position.
fn cut(g:&mut l::Graph,way:Way,row:usize,kind:Kind)->usize {
    *g.cuts.entry(way).or_insert_with(|| {
        let here=g.nodes.len();
        g.nodes.push(l::Node {row,loop_end:0,kind,label:format!("edge {way}")});
        here
    })
}

fn graph(t:&Table) -> l::Graph {
    let mut g = l::Graph { body:t.def.index.as_u32() as usize, name:t.name.clone(),
        tails:t.source.tails.clone(), retries:t.source.retries.clone(),
        repeated:t.source.repeated.iter().filter_map(|(&n,r)| r.common_path.then_some((n,r.first))).collect(),
        ..Default::default() };
    for (n,row,position,loop_end,jumps) in t.source.graph_rows() {
        let kind = match position {
            Position::Code => Kind::Code,
            Position::ScopeEnd => Kind::ScopeEnd,
            Position::Meet => Kind::Meet,
            Position::Silent => Kind::Silent,
        };
        g.nodes.push(l::Node { row,loop_end,kind,label:format!("{:?}",t.graph.at(n)) });
        if let Some(scope)=t.source.sites[n].test_of {g.tests.insert(n,scope);}
        if jumps { g.jumps.push(n); }
    }
    for (e,n,site) in t.source.edge_jumps() {
        let point=cut(&mut g,e,site.row,Kind::Code);
        debug_assert_eq!(point,n);
        g.jumps.push(point);
    }
    g.source = (t.source.first.max(1)..=t.source.last.max(1)).map(|r|(r,r,String::new())).collect();
    g.start = g.nodes.len();
    g.nodes.push(l::Node { row:t.source.first.max(1),loop_end:0,kind:Kind::Code,label:"entry".into() });
    g.edges = t.graph.edges.iter().map(|e| (e.from,e.to,e.again)).collect();
    g.edges.push((g.start,0,false));
    g.dead = vec![false;g.edges.len()];
    g
}

#[cfg(test)]
pub(crate) fn project(t:&Table)->Plan { plan(t).unwrap() }

pub(crate) fn plan(t:&Table) -> Result<Plan,Incomplete> {
    let (ledger,hidden) = events::collect(t).map_err(Incomplete::Drop)?.check(t).split(t);
    let mut slots = BTreeSet::new();
    for p in ledger.pins() {
        let s = owner(t,p.slot);
        let env = t.vars[s].storage==Storage::Capture && t.vars[s].parent.is_none();
        if t.vars[s].storage!=Storage::Return && !(env && p.tag=="param") {
            slots.insert(family(t,s));
            slots.insert(s);
            if let Key::Access(input)=p.why.fact {
                if t.operand(input).op==Operation::Borrow {
                    let b=&t.borrows[t.steps[input.at].loan.unwrap()];
                    if b.through.len()>1 {
                        for &place in &b.through {
                            let member=owner(t,place);
                            slots.insert(family(t,member));
                            slots.insert(member);
                        }
                    }
                }
            }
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
        let on = t.column_intervals(s);
        let waiting=t.source.bindings.get(&s).is_some_and(|b| b.uninitialized);
        let mut states:Vec<_> = on.iter().map(|i|state(i,waiting)).collect();
        // An opaque call can choose between several arguments. Its
        // written destination exists only at the write, without a
        // binding whose state could be followed across a gap.
        if v.storage==Storage::Indirect {states.fill(l::State::NOTHING);}
        let mut idle=BTreeSet::new();
        let mut stopped=BTreeSet::new();
        for (e,i) in on.iter().enumerate() {
            match i.tenure {
                Tenure::Within=>{},
                Tenure::AfterUse if states[e]==l::State::NOTHING=>{},
                Tenure::AfterUse=>{states[e]=l::State::NOTHING;idle.insert(e);}
                Tenure::Spent=>{states[e]=l::State::NOTHING;stopped.insert(e);}
            }
        }
        let given = matches!(v.storage,Storage::Argument|Storage::Capture) || v.incoming_static();
        let enters = if given { l::State::of("own") } else { l::State::NOTHING };
        states.push(enters);
        let reference = match v.ty.reference { Some(How::Shared)=>"ref",Some(How::Mutable)=>"mut",_=>"own" };
        let name=v.name.text.clone();
        g.columns.push(l::Column { name,hash:(c+1) as u64,places:format!("_{}",s),reference:reference.into(),
            visible_from:t.source.visible_from(v),
            needs_drop:v.ty.needs_drop,writable:v.writable,enters,given,states,
            idle,stopped,marks:vec![] });
        intervals.push(on);
    }
    let column:Vec<_> = (0..t.vars.len()).map(|s| ids.get(&owner(t,s)).copied()).collect();
    let mut pins = vec![vec![];slots.len()];
    for p in ledger.pins() {
        if let Some(c) = column[p.slot] {
            let departure=match (p.tag,p.why.fact,p.why.way) {
                (tag,Key::End(i),Some(e))=>(tag=="gives" && t.stops_at_choice(i,&intervals[c][e]) || t.ends_in_its_test(i))
                    .then(||t.graph.edges[e].from),
                _=>None,
            };
            let node = departure.unwrap_or_else(||match (p.why.fact,p.why.way) {
                (Key::Entry(_),_) => g.start,
                (_,Some(way)) => cut(&mut g,way,p.why.row,Kind::Meet),
                _=>p.at,
            });
            // A silent check may be the last use, or the entry
            // into a written arm on which a loan ends. Its mark
            // makes it a position of its own, before the next code.
            if g.nodes[node].kind==Kind::Silent && matches!(p.why.fact,Key::End(_)) {
                g.nodes[node].kind=Kind::Meet;
            }
            let tag = match (p.tag,p.why.fact) {
                ("move",_) if p.slot!=slots[c]=>"part",
                // The owner's own cleanup is an action on this branch
                // even when only the fields have values to drop. Scope
                // claims still decide the triangles after contraction.
                ("scope",Key::Cleanup(i)) if t.cleanup[i].place==p.slot &&
                    t.cleanup[i].frequency==Frequency::Always=>"drop",
                _=>p.tag,
            };
            let mut add=|exit| {
                g.columns[c].marks.push(l::Mark { node,what:tag.into(),exit });
                pins[c].push(p.why.clone());
            };
            match p.why.fact {
                Key::Cleanup(i)|Key::Member(i)=>add(l::Occurs::Only(t.cleanup[i].jump)),
                Key::FieldEnd(i)=>add(l::Occurs::Only(t.cleanup[t.field_ends[i].cleanup].jump)),
                Key::Access(_)|Key::Scope(..) if matches!(p.why.data,Fact::Event {what:Event::Leaves {..},..})=>{
                    if let Some(visits)=t.scope_visits(p.slot,p.at) {
                        for jump in visits {add(l::Occurs::Only(jump));}
                    } else {add(l::Occurs::Every);}
                }
                _=>add(l::Occurs::Every),
            }
        }
    }
    Ok(Plan { graph:g,slots,ledger,hidden,pins,intervals,column,gaps:Default::default() })
}

#[derive(Debug,Serialize)]
pub(crate) enum Incomplete {
    Capture(usize),
    Endpoint {key:Key,tip:Tip},
    ScopeChoice([Point;2]),
    Delivery([Point;2]),
    Drop(UnprovedDrop),
}

impl Plan {
    /// In the interior of an expression, a stretch carries the state at
    /// the point where the code beside it runs: at a join when the piece
    /// carries every entrance, at a call when the rows beside the stretch
    /// lie inside a closure passed to that call (so two-phase activations
    /// in force during the call are reflected directly), and otherwise
    /// along the entering edge `e` (before the call activates).
    fn on_piece(t:&Table,p:&l::Piece,e:Way,above:usize,below:usize) -> At {
        let Some(q)=t.graph.edges.get(e) else { return At::Before(0); };
        let inputs=&t.graph.nodes[q.to].before;
        if inputs.len()>1 && inputs.iter().all(|k|p.edges.contains(k)) {
            return At::Before(q.to);
        }
        if t.steps[q.to].call.is_some()
            && t.graph.at(q.from).block==t.graph.at(q.to).block
            && t.steps.iter().enumerate().any(|(made,step)| {
                step.closure.is_some()
                    && t.routes.result(made)==Some(Sink::Call(q.to))
                    && t.source.span_rows(t.graph.nodes[made].span)
                        .is_some_and(|(first,last)| first<below && above<last)
            })
        {
            return At::Before(q.to);
        }
        At::Along(e)
    }

    /// An instruction can own both the first shared gap before it
    /// and a dot where it runs. The gap starts at the closing brace.
    /// Close the incoming lanes there, retaining the actual instruction
    /// and all of its pins at the other end of the new stretch.
    fn meetings(&self,t:&Table,c:usize,d:&mut l::Drawn) {
        let mut arrivals=BTreeMap::<usize,Vec<usize>>::new();
        for (j,p) in d.pieces.iter().enumerate() {arrivals.entry(p.to).or_default().push(j);}
        let mut fresh=d.rows.keys().chain(d.meets.keys()).copied().max().unwrap_or(0)+1;
        let mut replaced=BTreeSet::new();
        for (to,parts) in arrivals {
            if parts.len()<2 {continue;}
            let bottom=d.rows[&to];
            let above=parts.iter().map(|&i|d.rows[&d.pieces[i].from]).max().unwrap();
            if bottom<=above {continue;}
            let paths=parts.iter().map(|&j|&d.pieces[j]);
            let all=paths.clone().flat_map(|p|p.edges.iter().copied()).collect();
            let gap=|r|t.source.ops.opening(&t.graph,r,&all,&self.intervals[c]);
            let opening=gap(bottom);
            let Opening::Here(at,_)=opening else {continue};
            let n=t.graph.point(at);
            let allowed=|e:&Way|match at {
                At::Along(w)=>*e==w, At::Entering(id,_)=>t.source.ops.cuts[id.0].ways.contains(e),
                At::Before(_)=>true,
            };
            let inputs=t.graph.nodes[n].before.iter().copied().filter(allowed).collect::<BTreeSet<_>>();
            if inputs.is_empty() {continue;}
            let mut entering=&inputs;
            let inherited;
            // A common tail can carry several copies of one edge.
            // The inputs of the original join identify these copies.
            if let Some(exits)=t.source.cleanup.get(&n).filter(|x|x.len()>1) {
                if let Some(q)=paths.clone().flat_map(|p|&p.approaches).map(|&e|t.graph.edges[e].to)
                    .find(|j|t.source.cleanup.get(j)==Some(exits)) {
                    inherited=t.graph.nodes[q].before.iter().copied().collect();
                    entering=&inherited;
                }
            }
            let carries=|p:&l::Piece,e:&Way|p.edges.contains(e)||p.approaches.contains(e);
            if entering.len()<2 || !entering.iter().all(|e|paths.clone().any(|p|carries(p,e))) ||
                !paths.clone().all(|p|entering.iter().any(|e|carries(p,e))) {continue;}
            let mut top=bottom-1;
            while top>above && gap(top)==opening {top-=1;}
            if paths.clone().any(|p|p.passes.iter().any(|v|d.rows.get(v).is_some_and(|&r|r>top))) {continue;}
            let joint=t.interval(self.slots[c],at,&self.intervals[c]);
            if joint.tenure!=Tenure::Within {continue;}
            let stroke=state(&joint,false);
            let node=fresh;
            fresh+=1;
            d.rows.insert(node,top);
            let lane=d.meets[&to];
            d.meets.insert(node,lane);
            if let Some(before)=d.before.get(&to).cloned() {d.before.insert(node,before);}
            for j in parts {
                let p=&mut d.pieces[j];
                if d.rows[&p.from]==top {
                    let from=d.meets[&p.from];
                    if from!=lane {d.inlets.entry(node).or_default().insert(from);}
                    replaced.insert(j);
                    continue;
                }
                p.to=node;
                p.rows.retain(|&r|r<=top);
                p.rows.insert(top);
            }
            d.pieces.push(l::Piece {from:node,to,state:stroke,lane,rows:BTreeSet::from([top,bottom]),
                edges:inputs,passes:BTreeSet::new(),approaches:BTreeSet::new()});
        }
        let mut index=0;
        d.pieces.retain(|_| {let keep=!replaced.contains(&index);index+=1;keep});
    }

    fn boundary(&self,t:&Table,ways:&Occurrences,c:usize,at:At,row:usize,wait:bool,span:Option<(usize,usize)>) -> (Line,l::Ink) {
        let s=t.evaluation(self.slots[c],at);
        let (n,way)=(t.graph.point(at),at.way());
        let site=evidence(t,Key::Line(s,at),n,way);
        if wait {return (Line {site,stretch:Stretch::Elsewhere},l::Ink::Wait)}
        if let Some((above,below))=span {
            // Expression interiors have no insertion point. Their
            // line still leaves a precise instruction of the body.
            let raw=t.interval(s,at,&self.intervals[c]);
            let waiting=t.source.bindings.get(&s).is_some_and(|b| b.uninitialized);
            return (Line {site,stretch:Stretch::Inside{above,below}},l::Ink::Here(state(&raw,waiting)));
        }
        let GapAnswer {status,..}=self.gap(t,ways,c,at,row);
        let ink=ink(&status);
        (Line {site,stretch:Stretch::Here(status)},l::Ink::Here(ink))
    }

    /// Lines and ends refer to a single result at each written
    /// position, including gaps between statements on the same row.
    fn gap(&self,t:&Table,ways:&Occurrences,c:usize,at:At,row:usize)->GapAnswer {
        self.gaps.borrow_mut().entry((c,at,ModelRow(row))).or_insert_with(|| {
            let s=t.evaluation(self.slots[c],at);
            let interval=t.interval(s,at,&self.intervals[c]);
            GapAnswer {status:explain::edge(t,s,at,ways.deadline(t,ModelRow(row),&interval),&interval,&|m|ways.row(t,m)),
                loans:interval.group(t).map(|l|l.loan).collect()}
        }).clone()
    }

    /// Take any continuing borrow restriction solely from the drawn
    /// stretches leaving `row` on `s`'s column, and only when every
    /// stretch leaving `row` agrees on the same ongoing restriction.
    /// A written alternative selects its entrance. An implicit one
    /// shares the decision, which can also lead to the surviving loan.
    fn following(&self,t:&Table,ways:&Occurrences,leaving:&[BTreeMap<usize,Vec<Option<At>>>],i:usize,row:usize,reason:&Reason)->Option<Following> {
        let r=&t.relations.ends[i];
        let from=r.edge.filter(|_|reason.entering || reason.jump.is_some())
            .map_or(At::Before(r.at),At::Along);
        let survives=reason.data.possible();
        let s=t.borrows[r.loan].place;
        let c=self.column[s]?;
        let ongoing=&t.limits.ends[i].continuing;
        let here=t.vars[s].name.place.as_ref()?;
        let stretches=leaving[c].get(&row)?;
        let mut gaps=BTreeSet::new();
        let mut agreed:Option<rustviz_words::Lending>=None;
        for &slot in stretches {
            let at=slot?;
            let answer=self.gap(t,ways,c,at,row);
            if !answer.loans.iter().any(|id|ongoing.contains(id) || survives && *id==r.loan) {return None;}
            let rustviz_words::State::Lent(limit)=answer.status else {return None};
            if limit.loan.what().place.as_ref()!=Some(here) || !t.source.ops.reaches(&t.graph,from,at) {return None;}
            if let Some(prev)=&agreed { if prev!=&limit {return None;} }
            else { agreed=Some(limit); }
            gaps.insert(at);
        }
        Some(Following {slot:self.slots[c],gaps,limit:agreed?})
    }

    fn add(&self,t:&Table,ways:&Occurrences,leaving:&[BTreeMap<usize,Vec<Option<At>>>],row:usize,mark:&mut Mark,reason:Reason) {
        if matches!(reason.data,Fact::Event {may:rustviz_words::Certainty::Possible(_),what:Event::Destruction(
            rustviz_words::Destruction::Old{..}),..}) && !ways.replacement.contains_key(&(reason.fact,reason.jump))
            && !ways.consequence(&reason) {
            mark.omitted.insert(reason.fact);
        }
        if let Key::End(i)=reason.fact {
            if let Some(after)=self.following(t,ways,leaving,i,row,&reason) {mark.following.insert(i,after);}
        }
        if !mark.causes.contains(&reason) { mark.causes.push(reason); }
    }

    /// A source gap belongs to the instruction that would follow an
    /// insertion there, even when contraction removed that instruction.
    /// Split only where this point changes. Waiting spans survive the
    /// split. Of two lanes at the same height, the one through that
    /// point is active and its sibling waits.
    fn lines(&self,t:&Table,ways:&Occurrences,c:usize,d:&mut l::Drawn) -> (Vec<Vec<Line>>, BTreeMap<usize,Vec<Option<At>>>) {
        let s=self.slots[c];
        // A contraction can leave the same entrance on several
        // pieces. Reserve one stroke for each compiler position.
        // Prefer the incident edge, then a piece on its straight
        // path. A waiting stroke can supply a missing entrance.
        let mut active=BTreeMap::new();
        let mut spans=Vec::new();
        for (i,p) in d.pieces.iter().enumerate() {
            let mut parts=Vec::new();
            for (a,b) in stretches(d,p) {
                let own=Self::on_piece(t,p,d.leaves.entering(p,a,b),a,b);
                let wait=l::waits(d,p.from,a,b);
                let mut gaps=Vec::new();
                for r in a+1..=b {
                    let gap=match t.source.ops.opening(&t.graph,r,&p.edges,&self.intervals[c]) {
                        Opening::Inside|Opening::Here(_,Crossing::Sole) if wait=>Opening::Away,
                        Opening::Here(at,_) if !t.has_storage(t.evaluation(s,at),at)=>Opening::Away,
                        here@Opening::Here(at,how)=>{
                            let rank=(how,wait,i);
                            active.entry((r,at)).and_modify(|old|*old=std::cmp::min(*old,rank)).or_insert(rank);
                            here
                        }
                        other=>other,
                    };
                    gaps.push(gap);
                }
                parts.push((a,b,own,wait,gaps));
            }
            spans.push(parts);
        }
        let mut lines=Vec::new();
        let mut leaving=BTreeMap::<usize,Vec<Option<At>>>::new();
        for (i,(p,stretches)) in d.pieces.iter_mut().zip(spans).enumerate() {
            let mut parts=Vec::new();
            for (a,b,own,wait,gaps) in stretches {
                let mut start=a;
                let mut cut=if wait {Opening::Away} else {Opening::Inside};
                for (r,gap) in (a+1..=b).zip(gaps) {
                    let here=match gap {
                        Opening::Here(at,_) if active[&(r,at)].2!=i=>Opening::Away,
                        other=>other,
                    };
                    if r>a+1 && here!=cut {
                        parts.push((start,r-1,own,cut));
                        start=r-1;
                    }
                    cut=here;
                }
                parts.push((start,b,own,cut));
            }
            let (text,ink)=parts.into_iter().map(|(a,b,own,cut)| {
                p.rows.extend([a,b]);
                let slot=match cut {
                    Opening::Here(at,_) => Some(at),
                    Opening::Inside | Opening::Away => None,
                };
                leaving.entry(a).or_default().push(slot);
                match cut {
                    Opening::Inside=>self.boundary(t,ways,c,own,a,false,Some((a,b))),
                    Opening::Here(at,_)=>self.boundary(t,ways,c,at,a,false,None),
                    Opening::Away=>self.boundary(t,ways,c,own,a,true,None),
                }
            }).unzip();
            d.ink.push(ink);
            lines.push(text);
        }
        (lines,leaving)
    }

    fn shown(&self,t:&Table,ways:&Occurrences,work:&super::visits::Work,leaving:&[BTreeMap<usize,Vec<Option<At>>>],c:usize,mut d:l::Drawn,lines:Vec<Vec<Line>>) -> Shown {
        let s=self.slots[c];
        let mut site=evidence(t,Key::Header(s),0,None);
        site.row=t.source.heading(&t.vars[s]);
        site.arms.clear();
        let header=Mark {causes:explain::header(t,s).into_iter().map(|rule|
            Reason {site:site.clone(),data:Fact::Rule(rule)}).collect(),..Default::default()};
        let mut dots=Vec::new();
        let mut visits=BTreeMap::new();
        for dot in &mut d.dots {
            let mut mark=Mark::default();
            for &(m,jump) in &dot.marks {
                let pin=&self.pins[c][m];
                let row=dot.row;
                let reason=ways.on_row(t,pin.clone(),row,jump);
                let reason=ways.on_dot(t,reason,c,dot);
                let node=self.graph.columns[c].marks[m].node;
                // A call supplying a replacement executes into a temporary.
                // The destination receives it only at the later store.
                let at=match &reason.data {
                    // A release on an edge can be drawn on the test
                    // rather than after it. Its order stays on the edge.
                    _ if let Some(e)=reason.way =>self.graph.cuts.get(&e).copied()
                        .unwrap_or(t.graph.edges[e].to),
                    Fact::Event {what:Event::Transfer(rustviz_words::Passage::Result {to,..}),..} =>
                        match to.at { Tip::Column(_,at)=>at, _=>node },
                    Fact::Event {what:Event::Transfer(rustviz_words::Passage::Lend {
                        duration:rustviz_words::Duration::Borrow {then:rustviz_words::Then::OnlyHere | rustviz_words::Then::NoReturn,..},..
                    }),..}=>t.takes_effect(reason.at),
                    _ if !matches!(reason.fact,Key::Entry(_))=>reason.at,
                    _=>node,
                };
                if let Some(rank)=work.rank(at,jump).or_else(||work.rank(node,jump)) {
                    visits.insert((reason.fact,jump),rank);
                }
                if hide::conditional_part(t,reason.fact,self.slots[c],ways.conditional(&reason)).is_some() {
                    mark.omitted.insert(reason.fact);
                }
                let duration=ways.duration(t,&self.column,row,&reason);
                self.add(t,ways,leaving,row,&mut mark,reason);
                if let Some(limit)=duration {self.add(t,ways,leaving,row,&mut mark,limit);}
            }
            mark.causes.sort_by_key(|r| {
                if let Some(&(id,after))=ways.replacement.get(&(r.fact,r.jump)) {return (0,id,after,None);}
                let rank=match &r.data {
                    Fact::Event {what:Event::Leaves {..},..} => 2,
                    Fact::Event {what:Event::Destruction(_),..} => 3,
                    _=>1,
                };
                // Field numbers follow the declaration, whereas slot
                // numbers can follow the order of arms in a pattern.
                let field=match r.fact {
                    Key::Member(i)=>{
                        let v=&t.vars[t.cleanup[i].member_value().0];
                        v.named_field().then_some(&v.key)
                    }
                    _=>None,
                };
                (rank,0,false,field)
            });
            (dot.falls,dot.tick_falls)=mark.drops(dot.spur);
            dots.push(mark);
        }
        super::order::place(t,work,ways,&d,&mut dots,&visits);
        let strand=super::strands::sections(t,s,&d,&lines,&|m|ways.row(t,m));
        Shown {slot:s,header,drawn:d,dots,lines,strand}
    }

    pub(super) fn returns(&self)->Vec<Reason> {
        self.ledger.arrows.iter().filter(|a|matches!(&a.transfer,rustviz_words::Passage::Result {to,..}
            if to.at==Tip::Caller || to.delivered.value.is_component())).map(|a| {
            let mut r = a.reason();
            if let rustviz_words::Passage::Result { to, .. } = &a.transfer {
                if let Tip::Column(_, at) = to.at { r.site.at = at; }
            }
            r
        }).collect()
    }

    pub fn draw(&self,t:&Table) -> Result<Picture,Incomplete> {
        self.observed(t,|_|{})
    }

    pub fn observed(&self,t:&Table,mut record:impl FnMut(&BTreeMap<usize,Vec<l::Visit>>))
        -> Result<Picture,Incomplete> {
        let results=self.returns();
        let mut ways=Occurrences::evaluated(t,&results);
        for r in self.ledger.entries.iter().flat_map(|e|&e.facts) {ways.delivery(t,r)?;}
        let pass=super::graph_lines::rows::pass(&self.graph);
        let builder=super::visits::Builder::new(t,&self.graph,&pass);
        let (drawn,caller,settled)=l::project(&self.graph,&results.iter().map(|r|r.at).collect::<Vec<_>>(),pass);
        let work=builder.group(&self.graph,&settled);
        for arrow in &self.ledger.arrows {
            if let Key::End(i)=arrow.site.fact {
                if t.limits.ends[i].drop.is_some() {ways.at_drop.insert(arrow.site.fact);}
            }
        }
        for (c,column) in self.graph.columns.iter().enumerate() {
            let groups=work.visits(column.marks.iter().map(|m|(m.node,m.exit)),|e|
                self.intervals[c].get(e).map_or(column.given,|i|i.state.value.stored || i.state.guard.is_some()));
            ways.column(t,&groups,&self.pins[c],Some(column))?;
            record(&groups);
        }
        let groups=work.visits(results.iter().map(|r|(r.at,l::Occurs::Every)),|_|true);
        ways.column(t,&groups,&results,None)?;
        record(&groups);

        ways.settled=settled;
        ways.locate_receipts(t);
        for (c,d) in drawn.iter().enumerate() {
            for dot in &d.dots {
                for &(pin,_) in &dot.marks {
                    if self.graph.columns[c].marks[pin].what!="gives" {
                        ways.placed(t,&self.pins[c][pin],ModelRow(dot.row));
                    }
                }
            }
            ways.position_arrows(&d.visits,&self.pins[c],Some(&self.graph.columns[c]));
        }
        ways.position_arrows(&caller,&results,None);
        let mut ends=super::ends::Ends::default();
        for (c,d) in drawn.iter().enumerate() {ends.column(t,&d.visits,&self.pins[c]);}
        ways.causes=ends.answer(t);
        ways.settle(t,&work,self,&drawn);
        let prepared:Vec<_>=drawn.into_iter().enumerate().map(|(c,mut d)| {
            self.meetings(t,c,&mut d);
            let (lines,out)=self.lines(t,&ways,c,&mut d);
            (d,lines,out)
        }).collect();
        let leaving:Vec<_>=prepared.iter().map(|(_,_,out)|out.clone()).collect();
        let columns:Vec<_>=prepared.into_iter().enumerate()
            .map(|(c,(d,lines,_))|self.shown(t,&ways,&work,&leaving,c,d,lines)).collect();
        // An assignment can receive a transfer at the same node
        // under its own key. Both ends of a return, however, carry
        // the exact release. Two loans on the same edge can end on
        // this column in different roles and on different strokes.
        #[derive(PartialEq,Eq,PartialOrd,Ord)]
        enum Anchor { Node(usize), Release(usize) }
        let anchor=|key,node|match key {
            Key::End(i)=>Anchor::Release(i),
            _=>Anchor::Node(node),
        };
        let mut points=BTreeMap::new();
        for (c,col) in columns.iter().enumerate() {
            for (d,dot) in col.drawn.dots.iter().enumerate() {
                for &(m,jump) in &dot.marks {
                    let node=self.graph.columns[c].marks[m].node;
                    points.insert((c,anchor(self.pins[c][m].fact,node),jump),End::Dot(c,d));
                }
            }
        }
        let resolve=|fact:&Reason,tip| match tip {
            Tip::Column(s,n) => {
                let node=match (fact.fact,fact.way) {
                    (Key::Entry(_),_)=>self.graph.start,
                    (Key::End(_),_)=>n,
                    (_,Some(e))=>self.graph.cuts[&e],
                    _=>n,
                };
                self.column[s].and_then(|c|points.get(&(c,anchor(fact.fact,node),fact.jump)).copied())
                    .ok_or(Incomplete::Endpoint {key:fact.fact,tip})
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
                .ok_or(Incomplete::Endpoint {key:directed.site.fact,tip:a})?;
            for &(row,jump) in visits {
                let reason=ways.on_row(t,directed.reason(),row,jump);
                let (from,to)=(resolve(&reason,a)?,resolve(&reason,b)?);
                let fact=ways.on_arrow(t,reason,row);
                let via=match fact.fact {
                    Key::Access(i)=>t.routes.paths.get(&i).and_then(|rs|
                        rs.iter().find(|r| r.to!=Sink::Read && super::events::route_tip(t,r)==b)
                            .or_else(|| rs.first())
                            .map(|r|r.via.clone())
                    ).unwrap_or_default(),
                    _=>vec![],
                };
                let endpoint=|end|match end {End::Call(n)=>End::Call(t.call_origin(n)),_=>end};
                let routes=between.entry((endpoint(from),endpoint(to),what)).or_default();
                let same=|&i:&usize| {
                    let a=&arrows[i];
                    let first=&a.mark.causes[0];
                    let dots=matches!((from,to),(End::Dot(..),End::Dot(..)));
                    matches!(what,What::Back {..}) ||
                        (from,to)==(a.from,a.to) && ways.same_receipt(first.fact,fact.fact) ||
                        super::ways::same_transfer(t,first,&fact,dots)
                };
                if let Some(i)=routes.iter().copied().find(same) {
                    let arrow=&mut arrows[i];
                    self.add(t,&ways,&leaving,row,&mut arrow.mark,fact);
                    arrow.via.push(via);
                    continue;
                }
                routes.push(arrows.len());
                let mut mark=Mark::default();
                let at=fact.at;
                self.add(t,&ways,&leaving,row,&mut mark,fact);
                arrows.push(Arrow {from,to,what,at,via:vec![via],mark});
            }
        }
        Ok(Picture {columns,arrows,caller,hidden:self.hidden.counts.clone(),settled:ways.settled,moved:ways.moved})
    }
}
