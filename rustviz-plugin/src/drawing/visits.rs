//! Operand and exit visits. There are no loop-header copies in this
//! graph. A visit belongs to the operation being evaluated and carries
//! the jump, if any, by which its shared cleanup was reached.
use super::graph_lines::{lines::{self,Visit},rows};
use crate::checker::*;
use std::collections::{BTreeMap,BTreeSet};

#[derive(Default)]
pub(super) struct Work {
    parts:Vec<Vec<Visit>>,
    occurrences:Vec<Vec<(usize,usize,usize)>>,
    previous:Vec<Vec<usize>>,
}

#[derive(Default)]
struct Node {
    incoming:Vec<(usize,Way)>,
    outgoing:Vec<(Option<usize>,Way)>,
}

pub(super) struct Builder {
    steps:Vec<(usize,Option<Point>)>,
    // A release inserted on an edge belongs to its origin, even
    // when its own mark is placed on the following row.
    regions:Vec<(Region,Point)>,
    nodes:Vec<Node>,
}

impl Builder {
    fn edge(&mut self,from:usize,to:Option<usize>,way:Way) {
        self.nodes[from].outgoing.push((to,way));
        if let Some(to)=to {self.nodes[to].incoming.push((from,way));}
    }

    pub fn new(t:&Table,g:&lines::Graph,p:&rows::Pass)->Self {
        let region=|&(n,jump):&(usize,Option<Point>)| if n==g.start { Region::Entry }
            else {t.source.region(n,jump)};
        let mut b=Self {
            steps:p.nodes.clone(),
            regions:p.nodes.iter().map(|z|(region(z),z.0)).collect(),
            nodes:(0..p.nodes.len()).map(|_|Node::default()).collect(),
        };
        // A release is on its own edge, between two instructions.
        // A competing edge also leaves the test, with no such release.
        let mut cut=BTreeMap::new();
        let forward=p.edges.iter().map(|&(from,to,e)|(from,Some(to),e));
        let back=p.back.iter().map(|&(from,_,e)|(from,None,e));
        for (from,to,e) in forward.chain(back) {
            if let Some(&point)=g.cuts.get(&e) {
                let at=*cut.entry((e,to)).or_insert_with(|| {
                    let n=b.nodes.len();
                    let jump=to.and_then(|i|p.nodes[i].1);
                    b.steps.push((point,jump));
                    b.regions.push(if jump==Some(point) {(Region::Jump(point),point)} else {b.regions[from]});
                    b.nodes.push(Node::default());
                    b.edge(n,to,e);
                    n
                });
                b.edge(from,Some(at),e);
            } else {b.edge(from,to,e);}
        }
        b
    }

    pub fn group(self,g:&lines::Graph,rows:&[usize])->Work {
        let edges=self.nodes.iter().enumerate().flat_map(|(i,q)|
            q.outgoing.iter().filter_map(move |&(j,_)|j.map(|n|(i,n)))).collect::<Vec<_>>();
        let order=rows::order(self.steps.len(),&edges);
        let mut position=vec![0;self.steps.len()];
        let mut previous=Vec::with_capacity(order.len());
        for (rank,&n) in order.iter().enumerate() {
            position[n]=rank;
            previous.push(self.nodes[n].incoming.iter().map(|&(i,_)|position[i]).collect());
        }
        let mut work=Work {previous,parts:vec![],occurrences:vec![vec![];g.nodes.len()]};
        // A close placed before its brace can be one outcome of
        // several tests on this row. Ask once across all their operands.
        // Other events keep their own operation, including every jump.
        let lifted=|n:usize| {
            let (at,jump)=self.steps[n];
            jump.is_none() && g.nodes[at].kind==rows::Kind::ScopeEnd &&
                rows[at]<g.nodes[at].row && matches!(self.regions[n].0,Region::Operation(..))
        };
        self.collect(&mut work,&order,&position,|n|!lifted(n),|p,n|self.regions[p].0==self.regions[n].0);
        if order.iter().any(|&n|lifted(n)) {
            let row=|n:usize| match self.regions[n] {
                (Region::Operation(id,..),at)=>Some((id,rows[at])),
                _=>None,
            };
            self.collect(&mut work,&order,&position,lifted,|p,n|row(n).is_some() && row(p)==row(n));
        }
        work
    }

    fn collect(&self,work:&mut Work,order:&[usize],position:&[usize],owns:impl Fn(usize)->bool,
               follows:impl Fn(usize,usize)->bool) {
        // All paths within one evaluation start at the very same
        // visit. Coming back after a nested operation starts a new
        // one, even if another edge can bypass the nested operation.
        // Otherwise the beginning and end of a single path could
        // appear to be alternatives. Every step also knows where
        // the paths leave, including a transfer into another group.
        let mut group=vec![usize::MAX;self.steps.len()];
        let mut index_of=vec![None;self.steps.len()];
        for &n in order {
            let incoming=&self.nodes[n].incoming;
            let entered=incoming.first().map(|&(p,_)|group[p]);
            group[n]=entered.filter(|&id|incoming.iter().all(|&(p,_)|
                group[p]==id && follows(p,n))).unwrap_or(n);
            if owns(n) && index_of[group[n]].is_none() {
                index_of[group[n]]=Some(work.parts.len());
                work.parts.push(vec![]);
            }
        }
        let mut local=vec![0;self.steps.len()];
        for &n in order {
            let id=group[n];
            let Some(index)=index_of[id] else {continue};
            let (point,jump)=self.steps[n];
            let node=&self.nodes[n];
            let inputs=node.incoming.iter().map(|&(prev,e)|((group[prev]==id).then_some(local[prev]),e,false)).collect();
            let mut exits=node.outgoing.iter().filter_map(|&(to,e)|
                to.is_none_or(|to|group[to]!=id).then_some(Some(e))).collect::<Vec<_>>();
            if node.outgoing.is_empty() {exits.push(None);}
            let part=&mut work.parts[index];
            local[n]=part.len();
            if owns(n) {work.occurrences[point].push((index,part.len(),position[n]));}
            part.push(Visit{point,jump,inputs,exits,pins:vec![]});
        }
    }
}

impl Work {
    /// The same order of instruction and edge visits used for the
    /// evaluation, with the chosen entrance of any shared cleanup.
    pub fn rank(&self,node:usize,jump:Option<Point>)->Option<usize> {
        self.occurrences[node].iter().find_map(|&(group,n,rank)|
            (self.parts[group][n].jump==jump).then_some(rank))
    }

    /// For each contributing visit, the other contributions that
    /// precede it along some path through this evaluation. Unrelated
    /// arms do not constrain one another. Follow only the interval
    /// between the contributions and reuse each earlier answer.
    pub fn preceding(&self,visits:&[Option<usize>])->Vec<BTreeSet<usize>> {
        let mut at=BTreeMap::<usize,Vec<usize>>::new();
        for (i,&step) in visits.iter().enumerate() {
            if let Some(n)=step {at.entry(n).or_default().push(i);}
        }
        let mut result=vec![BTreeSet::new();visits.len()];
        let Some(&start)=at.keys().next() else {return result};
        for (&n,here) in at.iter().skip(1) {
            let mut earlier=BTreeSet::new();
            let mut seen=BTreeSet::new();
            let mut todo=self.previous[n].clone();
            while let Some(prev)=todo.pop() {
                if prev<start || !seen.insert(prev) {continue;}
                if let Some(ids)=at.get(&prev) {
                    earlier.extend(ids);
                    earlier.extend(&result[ids[0]]);
                } else {todo.extend(&self.previous[prev]);}
            }
            for &i in here {result[i]=earlier.clone();}
        }
        result
    }
    pub fn visits(&self,pins:impl Iterator<Item=(usize,lines::Occurs)>,
                  stored:impl Fn(Way)->bool)->BTreeMap<usize,Vec<Visit>> {
        let mut parts=BTreeMap::new();
        for (pin,(node,exits)) in pins.enumerate() {
            for &(group,n,_) in &self.occurrences[node] {
                if !exits.on(self.parts[group][n].jump) {continue}
                let steps=parts.entry(group).or_insert_with(|| {
                    let mut steps=self.parts[group].clone();
                    for q in &mut steps {
                        for (_,e,active) in &mut q.inputs {*active=stored(*e);}
                    }
                    steps
                });
                steps[n].pins.push(pin);
            }
        }
        parts
    }
}
