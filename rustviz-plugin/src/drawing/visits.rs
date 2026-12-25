//! Operand and exit visits. There are no loop-header copies in this
//! graph. A visit belongs to the operation being evaluated and carries
//! the jump, if any, by which its shared cleanup was reached.
use super::graph_lines::{lines::{self,Visit},rows};
use crate::checker::*;
use std::collections::{BTreeMap,BTreeSet};

#[derive(Default)]
pub(super) struct Work {
    parts:Vec<Vec<Visit>>,
    occurrences:Vec<Vec<(usize,usize)>>,
}

#[derive(Default)]
struct Node {
    incoming:Vec<(usize,Way)>,
    outgoing:Vec<(Option<usize>,Way)>,
}

struct Builder {
    steps:Vec<(usize,Option<Point>)>,
    regions:Vec<Region>,
    nodes:Vec<Node>,
}

impl Builder {
    fn edge(&mut self,from:usize,to:Option<usize>,way:Way) {
        self.nodes[from].outgoing.push((to,way));
        if let Some(to)=to {self.nodes[to].incoming.push((from,way));}
    }

    fn new(t:&Table,g:&lines::Graph,p:&rows::Pass,shared:&BTreeSet<Way>)->Self {
        let region=|&(n,jump):&(usize,Option<Point>)| if n==g.start { Region::Entry }
            else {t.source.region(n,jump)};
        let mut b=Self {
            steps:p.nodes.clone(),
            regions:p.nodes.iter().map(region).collect(),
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
                    b.steps.push((point,to.and_then(|i|p.nodes[i].1)));
                    let selected=t.source.selected(&t.graph,e).filter(|_|!shared.contains(&e));
                    b.regions.push(selected.unwrap_or(b.regions[from]));
                    b.nodes.push(Node::default());
                    b.edge(n,to,e);
                    n
                });
                b.edge(from,Some(at),e);
            } else {b.edge(from,to,e);}
        }
        b
    }

    fn group(self,g:&lines::Graph)->Work {
        // All paths within one evaluation start at the very same
        // visit. Coming back after a nested operation starts a new
        // one, even if another edge can bypass the nested operation.
        // Otherwise the beginning and end of a single path could
        // appear to be alternatives. Every step also knows where
        // the paths leave, including a transfer into another group.
        let mut group=vec![usize::MAX;self.steps.len()];
        let mut work=Work {parts:vec![],occurrences:vec![vec![];g.nodes.len()]};
        let edges=self.nodes.iter().enumerate().flat_map(|(i,q)|
            q.outgoing.iter().filter_map(move |&(j,_)|j.map(|n|(i,n)))).collect::<Vec<_>>();
        let mut local=vec![0;self.steps.len()];
        let order=rows::order(self.steps.len(),&edges);
        for &n in &order {
            let incoming=&self.nodes[n].incoming;
            let entered=incoming.first().map(|&(p,_)|group[p]);
            group[n]=entered.filter(|&id|incoming.iter().all(|&(p,_)|
                group[p]==id && self.regions[p]==self.regions[n])).unwrap_or_else(|| {
                work.parts.push(vec![]);
                work.parts.len()-1
            });
        }
        for n in order {
            let id=group[n];
            let (point,jump)=self.steps[n];
            let node=&self.nodes[n];
            let inputs=node.incoming.iter().map(|&(prev,e)|((group[prev]==id).then_some(local[prev]),e,false)).collect();
            let mut exits=node.outgoing.iter().filter_map(|&(to,e)|
                to.is_none_or(|to|group[to]!=id).then_some(Some(e))).collect::<Vec<_>>();
            if node.outgoing.is_empty() {exits.push(None);}
            let part=&mut work.parts[id];
            local[n]=part.len();
            work.occurrences[point].push((id,part.len()));
            part.push(Visit{point,jump,inputs,exits,pins:vec![]});
        }
        work
    }
}

impl Work {
    pub fn new(t:&Table,g:&lines::Graph,p:&rows::Pass,shared:&BTreeSet<Way>)->Self {
        Builder::new(t,g,p,shared).group(g)
    }

    pub fn visits(&self,pins:impl Iterator<Item=(usize,lines::Occurs)>,
                  stored:impl Fn(Way)->bool)->BTreeMap<usize,Vec<Visit>> {
        let mut parts=BTreeMap::new();
        for (pin,(node,exits)) in pins.enumerate() {
            for &(group,n) in &self.occurrences[node] {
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
