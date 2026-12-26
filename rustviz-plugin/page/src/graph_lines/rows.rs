//! The rows of a body's points, carried down along its graph: the second half
//! of the map from points to rows (`checker::source` has the first). Every
//! edge goes down. Standard library only.
use super::lines::Graph;
use std::collections::{BTreeMap, BTreeSet};

/// What a location is to a row.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// Code: on its row, and what runs after it is not drawn above it.
    Code,
    /// A scope's end: on its row, unless code that runs later stands above.
    ScopeEnd,
    /// Paths meet: on the row where what they leave ends, or on the next
    /// code's if that comes first.
    Meet,
    /// Shows nothing: wherever the path is.
    Silent,
}

/// The graph the rows are read off: every edge goes down. Each edge and
/// node names the one of the input it stands for.
pub(super) struct Unrolled { pub nodes: Vec<(usize, Option<usize>)>, pub edges: Vec<(usize, usize, usize)>, pub kinds: Vec<(usize, Kind)>,
    /// A loop's start at its end or a boundary between evaluations.
    pub copies: BTreeSet<usize>,
    /// Per node, the edges into it and out of it (`joined`).
    pub into: Vec<Vec<usize>>, pub out: Vec<Vec<usize>> }

impl Unrolled {
    /// A new pass through earlier source starts at the same height
    /// as its first evaluation. As at a loop, the edge leaves the old
    /// row and enters the new one. It has no stroke between them.
    /// Both boundaries keep that exact edge and neither adds a mark.
    pub fn passes(&mut self, g:&Graph, row:&mut Vec<usize>) {
        if g.retries.is_empty() {return;}
        let mut arrivals=Vec::new();
        for &mut (from,ref mut to,e) in &mut self.edges {
            if row[from]<=row[*to] {continue;}
            assert!(g.retries.contains_key(&e));
            let end=self.nodes.len();
            self.nodes.extend([self.nodes[*to],self.nodes[from]]);
            self.kinds.extend([(0,Kind::Silent);2]);
            self.copies.extend([end,end+1]);
            row.extend([row[from],row[*to]]);
            arrivals.push((end+1,*to,e));
            *to=end;
        }
        self.edges.extend(arrivals);
    }
    /// Once all edges are there.
    pub(super) fn joined(mut self) -> Self {
        (self.into, self.out) = (vec![Vec::new(); self.nodes.len()], vec![Vec::new(); self.nodes.len()]);
        for (i, e) in self.edges.iter().enumerate() { self.into[e.1].push(i); self.out[e.0].push(i); }
        self
    }
}

/// The paths of one evaluation before assigning any rows. A scope
/// shared by several jumps occurs separately on each way out. A
/// back edge is an exit of the current pass. The layout can later
/// repeat a test without creating a second source event.
pub struct Pass {
    pub nodes:Vec<(usize,Option<usize>)>,
    pub edges:Vec<(usize,usize,usize)>,
    pub back:Vec<(usize,usize,usize)>,
    index:BTreeMap<(usize,Option<usize>),usize>,
    next:Vec<Vec<usize>>,
}

pub fn pass(g:&Graph)->Pass {
    let mut next: Vec<Vec<usize>> = vec![Vec::new(); g.nodes.len()];
    for (i, e) in g.edges.iter().enumerate() { next[e.0].push(i); }
    let tails: BTreeSet<(usize, usize)> = g.tails.iter().copied().collect();
    let jumps: BTreeSet<usize> = g.jumps.iter().copied().collect();
    // (A node, and the jump whose way out it is on.)
    let mut nodes: Vec<(usize, Option<usize>)> = Vec::new();
    let mut index: BTreeMap<(usize, Option<usize>), usize> = BTreeMap::new();
    let mut edges = Vec::new();
    let mut back = Vec::new();
    let mut id = |key: (usize, Option<usize>), nodes: &mut Vec<_>, work: &mut Vec<usize>| *index.entry(key).or_insert_with(|| {
        nodes.push(key); work.push(nodes.len() - 1); nodes.len() - 1
    });
    let mut work = Vec::new();
    let start = id((g.start, None), &mut nodes, &mut work);
    debug_assert_eq!(start, 0);
    while let Some(n) = work.pop() {
        let (node, jump) = nodes[n];
        for &e in &next[node] {
            let (_, to, goes_back) = g.edges[e];
            if goes_back { back.push((n, to, e)); continue; }
            let on = g.cuts.get(&e).copied().filter(|j|jumps.contains(j))
                .or(jump).or(jumps.contains(&node).then_some(node));
            // (A jump leaves the way out it was on; a meeting point on the
            // way out is on it too.)
            let on = on.filter(|&j| tails.contains(&(to, j)) || g.nodes[to].kind == Kind::Meet
                && next[to].iter().all(|&e| tails.contains(&(g.edges[e].1, j))));
            let t = id((to, on), &mut nodes, &mut work);
            edges.push((n, t, e));
        }
    }
    Pass { nodes,edges,back,index,next }
}

pub(super) fn unroll(g:&Graph)->Unrolled { from_pass(g,pass(g)) }

pub(super) fn from_pass(g:&Graph,p:Pass)->Unrolled {
    let Pass {mut nodes,mut edges,back,index,next}=p;
    let mut kinds: Vec<(usize, Kind)> = nodes.iter().map(|&(n, _)| (g.nodes[n].row, g.nodes[n].kind)).collect();
    // What can come round to a loop's start.
    let heads: BTreeSet<usize> = back.iter().map(|b| b.1).collect();
    for head in heads {
        let body = {
            let mut prev: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
            for e in &g.edges { prev.entry(e.1).or_default().push(e.0); }
            let mut seen = BTreeSet::from([head]);
            let mut work: Vec<usize> = g.edges.iter().filter(|e| e.2 && e.1 == head).map(|e| e.0).collect();
            while let Some(n) = work.pop() { if seen.insert(n) { work.extend(prev.get(&n).into_iter().flatten()); } }
            seen
        };
        let end = nodes.len();
        nodes.push((head, None));
        // (Where the only ways round are `continue`s, the last code before one.)
        let end_row = body.iter().filter(|&&n| n != head && g.nodes[n].kind == Kind::Code).map(|&n| g.nodes[n].row).max().unwrap_or(0).max(g.nodes[head].loop_end);
        kinds.push((end_row, Kind::Meet));
        // The next evaluation of a test includes all its operands
        // and the decision even on separate rows. Stop before the
        // body, including when it starts on the very same row.
        let mut row = None;
        let mut first_test=None;
        let mut copy: BTreeMap<usize, usize> = BTreeMap::from([(head, end)]);
        let mut work = vec![head];
        let mut found = Vec::new();
        while let Some(n) = work.pop() {
            for &e in &next[n] {
                let (_, to, goes_back) = g.edges[e];
                if goes_back { continue; }
                // (What the test itself drops on its way out is dropped there.)
                if !body.contains(&to) && !drops_first(g, &next, to, end_row) { found.push((copy[&n], to, e, true)); continue; }
                if g.nodes[to].kind==Kind::Code {
                    let here=g.tests.get(&to).copied();
                    let test=*first_test.get_or_insert(here);
                    let start=*row.get_or_insert(g.nodes[to].row);
                    if test!=here || test.is_none() && start!=g.nodes[to].row {continue}
                }
                let new = !copy.contains_key(&to);
                let t = *copy.entry(to).or_insert_with(|| { nodes.push((to, None)); kinds.push((0, Kind::Silent)); nodes.len() - 1 });
                found.push((copy[&n], t, e, false));
                if new { work.push(to); }
            }
        }
        for (a, b, e, leaves) in found {
            if !leaves { edges.push((a, b, e)); continue; }
            // (A way out to code written inside the loop was drawn there, and
            // so was a jump. The loop's own test runs again at its end.)
            if jumps_out(g, &next, b, end_row) || next_code(g, &next, b).iter().any(|&r| r < end_row && row.is_none_or(|own| own < r)) { continue; }
            if let Some(&t) = index.get(&(b, None)) { edges.push((a, t, e)); }
        }
        for &(from, to, e) in &back { if to == head { edges.push((from, end, e)); } }
    }
    // Copies that lead to no way out go: that part of a pass isn't drawn twice.
    let copies: BTreeSet<usize> = (index.len()..nodes.len()).collect();
    loop {
        let from: BTreeSet<usize> = edges.iter().map(|e| e.0).collect();
        let before = edges.len();
        edges.retain(|e| !(copies.contains(&e.0) && copies.contains(&e.1) && !from.contains(&e.1)));
        if edges.len() == before { break; }
    }
    // A cut belongs to the edge, before its successor. Both halves
    // still refer to that exact edge for dataflow. Multiple visits to
    // a loop test reach the same exit cut, after the last pass.
    if !g.cuts.is_empty() {
        let mut cut = BTreeMap::new();
        let mut onward = Vec::new();
        for (_, to, way) in &mut edges {
            let Some(&node) = g.cuts.get(way) else { continue };
            if copies.contains(to) && !g.edges[*way].2 { continue; }
            *to = *cut.entry((*way,*to)).or_insert_with(|| {
                let id = nodes.len();
                nodes.push((node, nodes[*to].1));
                kinds.push((g.nodes[node].row, g.nodes[node].kind));
                onward.push((id, *to, *way));
                id
            });
        }
        edges.extend(onward);
    }
    Unrolled { nodes, edges, kinds, copies, into: Vec::new(), out: Vec::new() }
}

/// Whether a way out of a loop is a jump written inside it.
fn jumps_out(g: &Graph, next: &[Vec<usize>], from: usize, end: usize) -> bool {
    let (mut seen, mut work) = (BTreeSet::new(), vec![from]);
    while let Some(n) = work.pop() {
        if !seen.insert(n) { continue; }
        if g.jumps.contains(&n) { return true; }
        if g.nodes[n].kind != Kind::Code || g.nodes[n].row < end { work.extend(next[n].iter().map(|&e| g.edges[e].1)); }
    }
    false
}

/// Whether a way out of a loop ends something of the loop's test before any
/// other code, on a row above the loop's end.
fn drops_first(g: &Graph, next: &[Vec<usize>], from: usize, end: usize) -> bool {
    let (mut seen, mut work) = (BTreeSet::new(), vec![from]);
    while let Some(n) = work.pop() {
        let node = &g.nodes[n];
        if !seen.insert(n) || node.row >= end || !matches!(node.kind, Kind::ScopeEnd | Kind::Silent) { continue; }
        if node.kind == Kind::ScopeEnd && g.columns.iter().any(|c| c.marks.iter().any(|m| m.node == n)) { return true; }
        work.extend(next[n].iter().map(|&e| g.edges[e].1));
    }
    false
}

/// The rows of the first code on each way from a node.
fn next_code(g: &Graph, next: &[Vec<usize>], from: usize) -> BTreeSet<usize> {
    let (mut rows, mut seen, mut work) = (BTreeSet::new(), BTreeSet::new(), vec![from]);
    while let Some(n) = work.pop() {
        if !seen.insert(n) { continue; }
        if g.nodes[n].kind == Kind::Code { rows.insert(g.nodes[n].row); continue; }
        work.extend(next[n].iter().map(|&e| g.edges[e].1));
    }
    rows
}

/// The nodes, each after all that lead to it.
pub fn order(count: usize, edges: &[(usize, usize)]) -> Vec<usize> {
    let mut into = vec![0; count];
    let mut next = vec![Vec::new(); count];
    for &(a, b) in edges { into[b] += 1; next[a].push(b); }
    let mut ready: BTreeSet<usize> = (0..count).filter(|&n| into[n] == 0).collect();
    let mut out = Vec::new();
    while let Some(n) = ready.pop_first() {
        out.push(n);
        for &m in &next[n] { into[m] -= 1; if into[m] == 0 { ready.insert(m); } }
    }
    out
}

/// R1: the row of each node. Never above what ran before it on its path.
pub(super) fn rows(g: &Graph, u: &Unrolled) -> Vec<usize> {
    let pairs: Vec<(usize, usize)> = u.edges.iter().map(|e| (e.0, e.1)).collect();
    let order = order(u.nodes.len(), &pairs);
    let mut next = vec![Vec::new(); u.nodes.len()];
    let mut prev = vec![Vec::new(); u.nodes.len()];
    // Another candidate can evaluate the same guard again. Keep
    // the actual edge for every question about order and state.
    // Only its row floor is the floor at the previous candidate's
    // entry. This is an earlier point in the same pass.
    let mut entry=BTreeMap::new();
    if !g.retries.is_empty() {
        for (i,&(n,jump)) in u.nodes.iter().enumerate() {
            if jump.is_none() && !u.copies.contains(&i) {entry.insert(n,i);}
        }
    }
    for &(a,b,e) in &u.edges {
        next[a].push(b);
        let prior=g.retries.get(&e).filter(|_|u.nodes[b].0==g.edges[e].1)
            .and_then(|test|entry.get(test)).copied();
        prev[b].push(prior.unwrap_or(a));
    }
    // The rows of the next code after a node, one per way.
    let mut below: Vec<BTreeSet<usize>> = vec![BTreeSet::new(); u.nodes.len()];
    // The last straight part of a pass ends at the copy of the
    // test, even when a generated assignment names the header.
    let mut returning=vec![false;u.nodes.len()];
    for &n in order.iter().rev() {
        returning[n]=u.copies.contains(&n) || !next[n].is_empty() && next[n].iter().all(|&m|returning[m]);
        for &m in &next[n] {
            if u.kinds[m].1 == Kind::Code { below[n].insert(u.kinds[m].0); } else { let more = below[m].clone(); below[n].extend(more); }
        }
    }
    let last = g.source.last().map_or(usize::MAX, |s| s.0);
    let mut row = vec![0; u.nodes.len()];
    for &n in &order {
        let floor = prev[n].iter().map(|&m| row[m]).max().unwrap_or(0);
        let (own, kind) = u.kinds[n];
        // The next instruction can name the beginning of an
        // enclosing expression. It cannot follow a cleanup placed
        // below that expression. Keep both at the floor in that case.
        let first = below[n].first().copied().unwrap_or(usize::MAX);
        row[n] = match kind {
            // R2. The position of an edge jump is its own. Only its
            // successors have to stay on the row of that jump.
            _ if u.nodes[n].1.is_some_and(|j|j!=u.nodes[n].0) => floor,
            Kind::Code => own.max(floor),
            Kind::Meet if u.copies.contains(&n) => own.max(floor),
            Kind::ScopeEnd if returning[n] =>
                own.min(below[n].range(floor..).next().copied().unwrap_or(usize::MAX)).max(floor),
            Kind::ScopeEnd => own.min(first).max(floor),
            Kind::Meet => own.min(first).min(last).max(floor),
            Kind::Silent => floor,
        };
    }
    row
}
