//! One graph for all questions about order. A node is one MIR location. An
//! edge is a normal way through it. The borrow checker also has imaginary
//! and unwind edges; rustc's analyses run on the original body, including
//! those edges. They never become ways the learner can take.
use super::*;
use rustc_middle::mir::{BasicBlock, TerminatorKind as Term};
use std::collections::VecDeque;

impl Graph {
    pub fn point(&self,at:At)->Point {
        match at {At::Before(n)|At::Entering(_,n)=>n,At::Along(e)=>self.edges[e].to}
    }
}

#[derive(Debug)]
pub(crate) struct Node {
    pub at: Location,
    pub span: Span,
    pub row: usize,
    pub before: Vec<Way>,
    pub after: Vec<Way>,
}
#[derive(Clone, Copy, Debug)]
pub(crate) struct Edge {
    pub from: Point,
    pub to: Point,
    pub again: bool,
}
#[derive(Debug)]
pub(crate) struct Graph {
    pub nodes: Vec<Node>,
    pub edges: Vec<Edge>,
    starts: Vec<Option<Point>>,
    pub order: Vec<Point>,
}

/// Outcome of following an operand to another instruction before
/// its value is lost. Both ways leave the same decision.
#[derive(Debug,Clone,Copy,PartialEq,Eq)]
pub(crate) enum Reach { Always, Sometimes([Way;2]), Never }

/// Keep imaginary edges for rustc's initialization and move
/// questions. No unwind handler or cancellation of a future
/// supplies a second way of reaching a written operation.
pub(super) fn checked(body:&Body<'_>, block:BasicBlock)->Vec<BasicBlock> {
    let term=body[block].terminator();
    let mut next=match &term.kind {
        Term::Yield{resume,..}=>vec![*resume],
        // Async drop has a distinct cancellation edge even on an
        // ordinary Drop, and its target need not be a cleanup block.
        Term::Drop{target,..}=>vec![*target],
        _=>term.successors().filter(|&target|!body[target].is_cleanup).collect(),
    };
    // An external expansion can encode a panic with a SwitchInt
    // instead of an Assert terminator. Its generated failure arm
    // has no normal successor. A split written by the caller,
    // including one whose arm diverges, remains a real choice.
    if matches!(term.kind,Term::SwitchInt{..}) && generated(term.source_info.span) {
        next.retain(|&bb| {
            let stop=body[bb].terminator();
            !(matches!(stop.kind,Term::Call{target:None,..}) &&
                generated(stop.source_info.span) &&
                stop.source_info.span.source_callsite()==term.source_info.span.source_callsite())
        });
    }
    next.sort_unstable();
    next.dedup();
    next
}

fn generated(span:Span)->bool {
    span.from_expansion() && span.ctxt().outer_expn_data().macro_def_id.is_some_and(|d|!d.is_local())
}

fn normal(body:&Body<'_>,block:BasicBlock)->Vec<BasicBlock> {
    let term=body[block].terminator();
    let mut out=match &term.kind {
        Term::FalseEdge {real_target,..}|Term::FalseUnwind {real_target,..}=>vec![*real_target],
        _=>checked(body,block),
    };
    // Exhaustive discriminant tests have a compiler-only default
    // block. Its fake read and unreachable terminator remain in the
    // detached inventory. It cannot end a loan on a third source arm.
    if let Term::SwitchInt { targets,.. } = &term.kind {
        let other=targets.otherwise();
        let data=&body[other];
        if matches!(data.terminator().kind,Term::Unreachable) &&
            data.statements.iter().all(|s| matches!(s.kind,
                mir::StatementKind::FakeRead(_)|mir::StatementKind::PlaceMention(_)|
                mir::StatementKind::Coverage(_)|mir::StatementKind::Nop)) {
            out.retain(|&bb|bb!=other);
        }
    }
    out
}

impl Graph {
    pub fn new(tcx: TyCtxt<'_>, body: &Body<'_>) -> Self {
        let mut starts = vec![None; body.basic_blocks.len()];
        let mut nodes = Vec::new();
        let mut edges = Vec::new();
        let mut blocks = Vec::new();
        let mut todo = VecDeque::from([mir::START_BLOCK]);
        // Assign a contiguous range to each block. The node following a
        // terminator is NOT its successor, even for a straight-line program.
        while let Some(block) = todo.pop_front() {
            if starts[block.index()].is_some() { continue; }
            starts[block.index()] = Some(nodes.len());
            let next = normal(body, block);
            todo.extend(next.iter().copied());
            blocks.push((block, next));
            for statement_index in 0..=body[block].statements.len() {
                let at = Location { block, statement_index };
                let span = body.source_info(at).span;
                let row = source::row(tcx,span);
                nodes.push(Node { at, span, row, before: vec![], after: vec![] });
            }
        }
        for (block, next) in blocks {
            let start = starts[block.index()].unwrap();
            let last = start + body[block].statements.len();
            let mut link = |from: Point, to: Point| {
                nodes[from].after.push(edges.len());
                nodes[to].before.push(edges.len());
                edges.push(Edge { from, to, again: false });
            };
            for n in start..last { link(n, n+1); }
            for target in next { link(last, starts[target.index()].unwrap()); }
        }
        // A visiting ancestor closes a loop. Keeping that edge (with its
        // identity) lets dataflow iterate while the picture unrolls it once.
        let mut colour = vec![0; nodes.len()];
        let mut stack = vec![(0usize, 0usize)];
        let mut order = Vec::with_capacity(nodes.len());
        while let Some((n, cursor)) = stack.last_mut() {
            colour[*n] = 1;
            if let Some(&e) = nodes[*n].after.get(*cursor) {
                *cursor += 1;
                let to = edges[e].to;
                match colour[to] {
                    0 => stack.push((to, 0)),
                    1 => edges[e].again = true,
                    _ => {}
                }
            } else {
                colour[*n] = 2;
                order.push(*n);
                stack.pop();
            }
        }
        order.reverse();
        Self { nodes, edges, starts, order }
    }

    /// Predecessors at the start of a block, in the breadth-first
    /// order in which the normal edges were recorded.
    pub(super) fn previous_blocks(&self,bb:usize)->impl Iterator<Item=usize> + '_ {
        self.starts[bb].into_iter()
            .flat_map(|n|&self.nodes[n].before)
            .map(|&e|self.at(self.edges[e].from).block.index())
    }

    pub fn id(&self, at: Location) -> Option<Point> {
        let n = self.starts.get(at.block.index())?.as_ref()? + at.statement_index;
        (self.nodes.get(n)?.at == at).then_some(n)
    }
    pub fn at(&self, n: Point) -> Location { self.nodes[n].at }

    /// A transfer runs once per change to an incoming answer. Linear
    /// stretches share the same allocation until something changes.
    pub fn solve<T: Clone + PartialEq + Default>(
        &self,
        direction: Direction,
        seed: T,
        mut merge: impl FnMut(&mut T, &T),
        mut transfer: impl FnMut(Point, &mut Rc<T>),
    ) -> Vec<Rc<T>> {
        let mut out = vec![Rc::new(T::default()); self.nodes.len()];
        let mut queued = vec![true; self.nodes.len()];
        let backwards = direction == Direction::Backward;
        let mut queue = VecDeque::from(self.order.clone());
        if backwards { queue.make_contiguous().reverse(); }
        let seed = Rc::new(seed);
        while let Some(n) = queue.pop_front() {
            crate::checker::budget::Work::Graph.charge(1);
            queued[n] = false;
            let node = &self.nodes[n];
            let (incoming, outgoing) = if backwards { (&node.after, &node.before) } else { (&node.before, &node.after) };
            let other = |e: &usize, reverse: bool| if reverse { self.edges[*e].to } else { self.edges[*e].from };
            let mut previous = incoming.iter().map(|e| &out[other(e, backwards)]);
            let mut state = if !backwards && n == 0 { seed.clone() } else { previous.next().unwrap_or(&seed).clone() };
            for p in previous {
                if p != &state { merge(Rc::make_mut(&mut state), p); }
            }
            transfer(n, &mut state);
            if state == out[n] { continue; }
            out[n] = state;
            for e in outgoing {
                let q = other(e, !backwards);
                if !std::mem::replace(&mut queued[q], true) { queue.push_back(q); }
            }
        }
        out
    }

    /// Does the target post-dominate this point before the given
    /// boundary? Keep a path to each first outcome. Their common
    /// prefix ends at the decision that can bypass the target.
    pub fn reaches(&self,from:Point,target:Point,stop:impl Fn(Point)->bool,allows:impl Fn(Way)->bool)->Reach {
        if from==target {return Reach::Always}
        let mut entered=BTreeMap::new();
        let mut hit=false;
        let mut missed=None;
        self.through([from],Direction::Forward,|e| {
            if !allows(e) {return false}
            let n=self.edges[e].to;
            if n!=from {entered.entry(n).or_insert(e);}
            true
        },|n| {
            if hit && missed.is_some() {return false}
            if n==target {hit=true;return false}
            if self.nodes[n].after.is_empty() || n!=from && stop(n) {
                missed.get_or_insert(n);
                return false
            }
            true
        });
        if !hit {return Reach::Never}
        let Some(other)=missed else {return Reach::Always};
        let path=|mut n| {
            let mut ways=Vec::new();
            while n!=from {
                let e=entered[&n];
                ways.push(e);
                n=self.edges[e].from;
            }
            ways.into_iter().rev()
        };
        // Neither of the two terminal paths can be a prefix of the other.
        let fork=path(target).zip(path(other)).find(|(x,y)|x!=y).unwrap();
        Reach::Sometimes([fork.0,fork.1])
    }

    /// Reach a frontier in either direction. The visitor returns true to
    /// continue along this way, false to stop it. Each point is asked once.
    pub fn visit(&self, start: impl IntoIterator<Item=Point>, direction: Direction, repeat: bool, visit: impl FnMut(Point) -> bool) {
        self.through(start, direction, |e| repeat || !self.edges[e].again, visit);
    }

    pub fn through(&self, start: impl IntoIterator<Item=Point>, direction: Direction,
                   mut follows: impl FnMut(Way) -> bool, mut visit: impl FnMut(Point) -> bool) {
        let mut todo: Vec<_> = start.into_iter().collect();
        let mut seen = BTreeSet::new();
        while let Some(n) = todo.pop() {
            if !seen.insert(n) { continue; }
            crate::checker::budget::Work::Graph.charge(1);
            if !visit(n) { continue; }
            let outgoing = if direction == Direction::Forward { &self.nodes[n].after } else { &self.nodes[n].before };
            for &e in outgoing {
                let edge = self.edges[e];
                if follows(e) {
                    todo.push(if direction == Direction::Forward { edge.to } else { edge.from });
                }
            }
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Direction { Forward, Backward }

pub(crate) fn location<S: serde::Serializer>(at: &Location, s: S) -> Result<S::Ok, S::Error> {
    [at.block.index(), at.statement_index].serialize(s)
}
pub(crate) fn optional_location<S: serde::Serializer>(at: &Option<Location>, s: S) -> Result<S::Ok, S::Error> {
    at.map(|l| [l.block.index(), l.statement_index]).serialize(s)
}
