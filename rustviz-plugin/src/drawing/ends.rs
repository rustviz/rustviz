//! Does each way reach the end and release this loan here? Each row
//! contributes evidence to one answer for both dots and their arrow.
//! Rows never go back up, so a way that has left does not come back.
use super::{graph_lines::lines::Visit,ledger::*};
use crate::checker::*;
use rustviz_words::{EndCause,Keeper,NonEmpty};
use std::collections::{BTreeMap,BTreeSet};

/// A connected part of a row. Alternatives which never meet on their
/// shared row have lanes of their own, and so do implicit ways out.
type Lane=(usize,(usize,Option<Point>),Option<usize>);

/// A visit of a release, on one end of its arrow.
struct Release {
    id:usize,
    step:usize,
    jump:Option<Point>,
}

struct Question<'a> {
    row:&'a [Visit],
    releases:Vec<Release>,
}

/// Ways on this row carrying the loan. One made again in a loop is
/// another borrow, even if it is the same instruction.
#[derive(Clone,Copy,Default)]
struct Carried {
    earlier:Option<Trail>,
    fresh:Option<Trail>,
}
impl Carried {
    fn ways(self)->[Option<Trail>;2] {[self.earlier,self.fresh]}
}

#[derive(Default)]
pub(super) struct Ends<'a> {
    asked:BTreeMap<(usize,Lane),Question<'a>>,
    // A chain of tests can enter the same arm over different edges.
    // At that entrance each loan ends once, whichever test failed.
    entrances:BTreeMap<(usize,usize),BTreeSet<usize>>,
}

#[derive(Clone,Default)]
pub(super) struct Answers {
    shared:BTreeMap<(Key,Option<Point>),EndCause>,
    /// The arm entrance can name the unused holder(s). The earlier fork
    /// has the same choice, before the reader has selected an arm.
    branch:BTreeMap<(Key,Option<Point>,usize),NonEmpty<Keeper>>,
}
impl Answers {
    pub fn at(&self,key:Key,jump:Option<Point>,row:usize)->EndCause {
        match self.branch.get(&(key,jump,row)) {
            Some(holders)=>EndCause::Last {holders:holders.clone(),branch:true},
            None=>self.shared[&(key,jump)].clone(),
        }
    }
}

fn parts(row:&[Visit])->Vec<usize> {
    let mut of=(0..row.len()).collect::<Vec<_>>();
    for (k,step) in row.iter().enumerate() {
        for i in step.inputs.iter().filter_map(|&(i,..)|i) {
            let (a,b)=(of[i].min(of[k]),of[i].max(of[k]));
            for x in &mut of[..=k] {if *x==b {*x=a;}}
        }
    }
    of
}

impl<'a> Ends<'a> {
    pub fn column(&mut self,t:&Table,rows:&'a BTreeMap<usize,Vec<Visit>>,pins:&[Reason]) {
        for (&row,steps) in rows {
            let mut connected=None;
            for (step,visit) in steps.iter().enumerate() {
                for r in visit.pins.iter().map(|&p|&pins[p]) {
                    let Key::End(id)=r.fact else {continue};
                    let loan=t.relations.ends[id].loan;
                    if r.entering && visit.jump.is_none() {
                        if let Some(arm)=r.way.and_then(|e|t.source.entered_arm(&t.graph,e)) {
                            self.entrances.entry((loan,arm)).or_default().insert(id);
                        }
                    }
                    let first=connected.get_or_insert_with(||parts(steps))[step];
                    let first=(steps[first].point,steps[first].jump);
                    let lane=t.source.lane_on(&r.arms,r.at,visit.jump,row);
                    self.asked.entry((loan,(row,first,lane)))
                        .or_insert_with(||Question {row:steps,releases:vec![]})
                        .releases.push(Release {id,step,jump:visit.jump});
                }
            }
        }
    }

    pub fn answer(self,t:&Table)->Answers {
        let mut trails=Trails::new(t);
        let mut out=Answers::default();
        for ((loan,(row,_,lane)),q) in self.asked {
            let cause=q.cause(t,&mut trails,loan,lane);
            for r in q.releases {
                // A release can sit on different rows for the holder
                // and lender. Either endpoint may witness a bypass.
                let key=Key::End(r.id);
                if let EndCause::Last {holders,branch:true}=&cause {
                    out.branch.insert((key,r.jump,row),holders.clone());
                }
                let entry=out.shared.entry((key,r.jump)).or_insert_with(||cause.clone());
                match (&*entry,&cause) {
                    (EndCause::Sometimes(Some(_)),_)=>(),
                    (_,EndCause::Sometimes(_))=>*entry=cause.clone(),
                    (EndCause::Sometimes(_),_)=>(),
                    // Two exits may together cover the earlier row.
                    // This particular arrow still enters just one arm.
                    (EndCause::Last {branch:true,..},_)=>(),
                    (_,EndCause::Last {branch:true,..})=>*entry=cause.clone(),
                    _ if *entry!=cause=>*entry=EndCause::Every,
                    _=>()
                }
            }
        }
        // Only the choice is common. A last holder, if known, must
        // still be justified by that particular incoming edge.
        for ids in self.entrances.values().filter(|ids|ids.len()>1) {
            let key=|id|(Key::End(id),None);
            if !ids.iter().any(|&i|matches!(out.shared[&key(i)],EndCause::Sometimes(_))) {continue}
            for &i in ids {
                let cause=out.shared.get_mut(&key(i)).unwrap();
                if matches!(cause,EndCause::Sometimes(_)) {continue}
                let end=&t.relations.ends[i];
                let hit=trails.cross(Trail::default(),end.edge.unwrap());
                let choice=t.graph.nodes[end.at].after.iter().find_map(|&e| {
                    if !t.flow.loans(At::Along(e)).iter().any(|l|l.id==end.loan) {return None}
                    let kept=trails.cross(Trail::default(),e);
                    trails.split(hit,kept)
                });
                *cause=EndCause::Sometimes(choice);
            }
        }
        out
    }
}

impl Question<'_> {
    fn cause(&self,t:&Table,trails:&mut Trails<'_>,loan:usize,lane:Option<usize>)->EndCause {
        let of=parts(self.row);
        let here=of[self.releases[0].step];
        // A row where the arm is still being chosen is not only the arm's.
        // The code behind the arm can share the row, and chooses nothing.
        let mut before=vec![false;self.row.len()];
        for r in &self.releases {before[r.step]=true;}
        for (k,step) in self.row.iter().enumerate().rev() {
            if before[k] {for i in step.inputs.iter().filter_map(|&(i,..)|i) {before[i]=true;}}
        }
        let lane=lane.filter(|&a|t.source.arms[a].lane.is_some() || !self.row.iter().zip(&before).any(|(s,&b)|
            b && t.source.sites.get(s.point).is_some_and(|q|!q.arms.contains(&a))));
        let inside=|n:Point,e:Option<Way>|lane.is_none_or(|a|
            t.source.sites.get(n).is_some_and(|s|s.arms.contains(&a)) ||
            e.and_then(|e|t.source.edges.get(e)).is_some_and(|arms|arms.contains(&a)));
        let alive=|e:Way|e<t.graph.edges.len() && t.flow.loans(At::Along(e)).iter().any(|l|l.id==loan);
        // The layout draws neither the way back into a loop's head nor
        // the next pass after its test is repeated at the end. A borrow
        // made by that test belongs to the row where the loop starts.
        let drawn=self.row.iter().flat_map(|s|s.inputs.iter().map(|&(_,e,_)|e)
            .chain(s.exits.iter().copied().flatten())).collect::<BTreeSet<_>>();
        let edges=|n:Point,after:bool|t.graph.nodes.get(n).into_iter()
            .flat_map(move |q|if after {&q.after} else {&q.before}).copied();
        let mut at=Vec::<Carried>::with_capacity(self.row.len());
        let mut left=[None;2];
        let mut leave=|onward:Carried,exit:Option<Way>,trails:&mut Trails<'_>| {
            for (left,way) in left.iter_mut().zip(onward.ways()) {
                if left.is_none() {*left=way.map(|w|exit.map_or(w,|e|trails.cross(w,e)));}
            }
        };
        for (k,step) in self.row.iter().enumerate() {
            let mut ways=Carried::default();
            if of[k]==here {
                for &(prev,e,_) in &step.inputs {
                    let from=prev.map_or(Carried {earlier:Some(Trail::default()),fresh:None},|i|at[i]);
                    // Behind the arm a way has left its lane.
                    if alive(e) && prev.is_some_and(|i|inside(self.row[i].point,Some(e))) && !inside(step.point,None) &&
                        t.source.sites.get(step.point).is_some() {leave(from,Some(e),trails);}
                    // The step at a release still knows its own way in.
                    if !alive(e) && !step.pins.is_empty() && self.releases.iter().any(|r|
                        r.step==k && t.relations.ends[r.id].edge==Some(e)) || alive(e) {
                        ways.earlier=ways.earlier.or_else(||from.earlier.map(|w|trails.cross(w,e)));
                        ways.fresh=ways.fresh.or_else(||from.fresh.map(|w|trails.cross(w,e)));
                    }
                }
            }
            if of[k]!=here {at.push(ways);continue}
            for e in edges(step.point,false).filter(|&e|t.graph.edges[e].again && !drawn.contains(&e) && alive(e)) {
                ways.earlier=ways.earlier.or_else(||Some(trails.cross(Trail::default(),e)));
            }
            at.push(ways);
            let mut onward=ways;
            if t.steps.get(step.point).is_some_and(|s|s.loan==Some(loan)) {
                onward=Carried {earlier:None,fresh:Some(ways.earlier.or(ways.fresh).unwrap_or_default())};
                at[k]=onward;
            }
            let again=edges(step.point,true).filter(|e|!drawn.contains(e)).map(|e|(Some(e),Carried {fresh:None,..onward}));
            for (exit,onward) in step.exits.iter().map(|&e|(e,onward)).chain(again) {
                if !inside(step.point,exit) {continue}
                let leaves=match exit {
                    Some(e)=>alive(e),
                    None=>t.relations.returned.contains(&loan),
                };
                if !leaves {continue}
                leave(onward,exit,trails);
            }
        }
        for r in &self.releases {
            let end=&t.relations.ends[r.id];
            for (ended,kept) in at[r.step].ways().into_iter().zip(left) {
                let (Some(ended),Some(kept))=(ended,kept) else {continue};
                let ended=end.edge.map_or(ended,|e|trails.cross(ended,e));
                return EndCause::Sometimes(trails.split(ended,kept));
            }
        }
        if let Some(choice)=self.releases.iter().find_map(|r|t.release_choice(r.id)) {
            return EndCause::Sometimes(Some(choice))
        }
        // A test can skip the holder's final use. The loan ends
        // on both ways, but for different reasons.
        if self.releases.iter().any(|r|t.limits.ends[r.id].missing_on.is_some()) {return EndCause::Every}
        let holder=|r:&Release|t.limits.ends[r.id].named(t);
        let Some(last)=holder(&self.releases[0]) else {return EndCause::Every};
        if !self.releases.iter().all(|r|holder(r)==Some(last)) {return EndCause::Every}
        // The choice stands above this row, and its other ways keep the loan.
        let branch=self.releases.iter().any(|r| {
            let end=&t.relations.ends[r.id];
            !end.certain && !self.row.iter().any(|s|s.point==end.at)
        });
        let holders=NonEmpty::collect(last.iter().map(|&s|Keeper(t.vars[s].name.clone()))).unwrap();
        EndCause::Last {holders,branch}
    }
}
