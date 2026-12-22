//! The rules: from a body's graph to the lines of each column. Nothing here
//! knows rustc, and no rule asks which Rust construct is written somewhere.
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write;

/// What a location is to a row.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Kind {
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

#[derive(Clone, Debug)]
pub(crate) struct Node { pub row: usize, pub loop_end: usize, pub kind: Kind, pub label: String }
#[derive(Clone, Debug)]
pub(crate) struct Mark { pub node: usize, pub what: String }
#[derive(Clone, Debug)]
pub(crate) struct Column {
    pub name: String,
    pub needs_drop: bool,
    pub writable: bool,
    /// The state the function starts with.
    pub enters: String,
    /// Per edge of the graph.
    pub states: Vec<String>,
    pub marks: Vec<Mark>,
}
#[derive(Clone, Debug, Default)]
pub(crate) struct Graph {
    pub name: String,
    pub source: Vec<(usize, String)>,
    pub nodes: Vec<Node>,
    /// From, to, and whether it goes back to a loop's start.
    pub edges: Vec<(usize, usize, bool)>,
    pub start: usize,
    /// The jumps, and with each the scope ends run on its way out.
    pub jumps: Vec<usize>,
    pub tails: Vec<(usize, usize)>,
    pub columns: Vec<Column>,
}

/// A piece of a line: a path between two row nodes, in one state.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Piece {
    pub from: usize,
    pub to: usize,
    pub state: String,
    /// The rows its paths run code on, ends included.
    pub rows: BTreeSet<usize>,
    /// The edges of MIR it stands for.
    pub edges: BTreeSet<usize>,
    pub lane: usize,
}
#[derive(Clone, Debug)]
pub(crate) struct Dot { pub node: usize, pub row: usize, pub what: BTreeSet<String>, pub lane: usize, pub spur: bool }
#[derive(Clone, Debug, Default)]
pub(crate) struct Drawn {
    pub name: String,
    pub writable: bool,
    pub pieces: Vec<Piece>,
    pub dots: Vec<Dot>,
    pub lanes: usize,
    /// Row of each row node.
    pub rows: BTreeMap<usize, usize>,
    /// Edges between two rows with a value on them, and those of them that
    /// no piece in their state stands for.
    pub valued: usize,
    pub unlined: Vec<String>,
}

pub(crate) const NOTHING: &str = "-";

// ---------------------------------------------------------------- the graph

/// The graph the rows are read off: every edge goes down. Each edge and
/// node names the one of the input it stands for.
struct Unrolled { nodes: Vec<(usize, Option<usize>)>, edges: Vec<(usize, usize, usize)>, kinds: Vec<(usize, Kind)> }

/// R2, R3: a jump's scope ends stand once per jump, on the jump's row; an
/// edge back to a loop's start goes to a copy of that start at the loop's
/// end, with the ways out the start itself has.
fn unroll(g: &Graph) -> Unrolled {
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
            let on = jump.or(jumps.contains(&node).then_some(node));
            // (A jump leaves the way out it was on; a meeting point on the
            // way out is on it too.)
            let on = on.filter(|&j| tails.contains(&(to, j)) || g.nodes[to].kind == Kind::Meet
                && next[to].iter().all(|&e| tails.contains(&(g.edges[e].1, j))));
            let t = id((to, on), &mut nodes, &mut work);
            edges.push((n, t, e));
        }
    }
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
        kinds.push((g.nodes[head].loop_end, Kind::Meet));
        // The start's own row: its code up to where another row's begins.
        let mut row = None;
        let mut copy: BTreeMap<usize, usize> = BTreeMap::from([(head, end)]);
        let mut work = vec![head];
        let mut found = Vec::new();
        while let Some(n) = work.pop() {
            for &e in &next[n] {
                let (_, to, goes_back) = g.edges[e];
                if goes_back { continue; }
                if !body.contains(&to) { found.push((copy[&n], to, e, true)); continue; }
                if g.nodes[to].kind == Kind::Code && *row.get_or_insert(g.nodes[to].row) != g.nodes[to].row { continue; }
                let new = !copy.contains_key(&to);
                let t = *copy.entry(to).or_insert_with(|| { nodes.push((to, None)); kinds.push((0, Kind::Silent)); nodes.len() - 1 });
                found.push((copy[&n], t, e, false));
                if new { work.push(to); }
            }
        }
        for (a, b, e, leaves) in found {
            if !leaves { edges.push((a, b, e)); continue; }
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
    Unrolled { nodes, edges, kinds }
}

/// The nodes, each after all that lead to it.
fn order(count: usize, edges: &[(usize, usize)]) -> Vec<usize> {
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
fn rows(g: &Graph, u: &Unrolled) -> Vec<usize> {
    let pairs: Vec<(usize, usize)> = u.edges.iter().map(|e| (e.0, e.1)).collect();
    let order = order(u.nodes.len(), &pairs);
    let mut next = vec![Vec::new(); u.nodes.len()];
    let mut prev = vec![Vec::new(); u.nodes.len()];
    for &(a, b) in &pairs { next[a].push(b); prev[b].push(a); }
    // The first row of the code after a node (none: nothing bounds it).
    let mut below = vec![usize::MAX; u.nodes.len()];
    for &n in order.iter().rev() {
        below[n] = next[n].iter().map(|&m| if u.kinds[m].1 == Kind::Code { u.kinds[m].0.min(below[m]) } else { below[m] }).min().unwrap_or(usize::MAX);
    }
    let last = g.source.last().map_or(usize::MAX, |s| s.0);
    let mut row = vec![0; u.nodes.len()];
    // The last row of code on the way to each node.
    let mut code = vec![0; u.nodes.len()];
    for &n in &order {
        let floor = prev[n].iter().map(|&m| row[m]).max().unwrap_or(0);
        let (own, kind) = u.kinds[n];
        row[n] = match kind {
            // (R2: on a jump's way out nothing has a row of its own.)
            _ if u.nodes[n].1.is_some() => floor,
            Kind::Code => own.max(floor),
            Kind::ScopeEnd => own.min(below[n]).max(floor),
            // (Code of one of several paths on that row: they meet below it.)
            Kind::Meet => {
                let own = own.max(floor);
                let ran = prev[n].iter().map(|&m| code[m]).max().unwrap_or(0);
                let apart = ran == own && prev[n].iter().any(|&m| code[m] < ran);
                (own + usize::from(apart)).min(below[n]).min(last).max(floor)
            }
            Kind::Silent => floor,
        };
        code[n] = if kind == Kind::Code { row[n] } else { prev[n].iter().map(|&m| code[m]).max().unwrap_or(0) };
    }
    row
}

// ------------------------------------------------------------- one column

/// R4: what runs on one row, one after the other, is one node.
fn contract(u: &Unrolled, row: &[usize]) -> Vec<usize> {
    let mut group: Vec<usize> = (0..u.nodes.len()).collect();
    fn root(group: &mut [usize], n: usize) -> usize {
        let mut n = n;
        while group[n] != n { group[n] = group[group[n]]; n = group[n]; }
        n
    }
    for &(a, b, _) in &u.edges {
        if row[a] == row[b] { let (a, b) = (root(&mut group, a), root(&mut group, b)); group[a.max(b)] = a.min(b); }
    }
    (0..u.nodes.len()).map(|n| root(&mut group, n)).collect()
}

fn reach(pieces: &[Piece], from: usize, by: &dyn Fn(&Piece) -> bool) -> BTreeSet<usize> {
    let mut seen = BTreeSet::from([from]);
    let mut work = vec![from];
    while let Some(n) = work.pop() {
        for p in pieces.iter().filter(|p| p.from == n && by(p)) { if seen.insert(p.to) { work.push(p.to); } }
    }
    seen
}

/// Another way from a piece's start to its end, all in its state.
fn other_way(pieces: &[Piece], i: usize) -> Option<Vec<usize>> {
    let p = &pieces[i];
    let mut by: BTreeMap<usize, usize> = BTreeMap::new();
    let mut work = vec![p.from];
    while let Some(n) = work.pop() {
        for (j, q) in pieces.iter().enumerate() {
            if j == i || q.from != n || q.state != p.state || by.contains_key(&q.to) { continue; }
            by.insert(q.to, j);
            work.push(q.to);
        }
    }
    let mut way = Vec::new();
    let mut n = p.to;
    while n != p.from { let &j = by.get(&n)?; way.push(j); n = pieces[j].from; }
    Some(way)
}

/// R5: two paths share a line while they agree. Repeats until nothing changes:
/// a node with one way in and one way out in the same state is no fork; a
/// piece is no line of its own where another way in the same state leads
/// from its start to its end.
fn share(pieces: &mut Vec<Piece>, start: usize, row: &dyn Fn(usize) -> usize) {
    loop {
        // (Longest first: the way over the rows stays.)
        pieces.sort_by_key(|p| (std::cmp::Reverse(row(p.to) - row(p.from)), p.rows.len(), p.from, p.to));
        if let Some((i, way)) = (0..pieces.len()).find_map(|i| Some((i, other_way(pieces, i)?))) {
            // What it stood for, the other way stands for from now on.
            let gone = pieces[i].clone();
            for j in way {
                let (a, b) = (row(pieces[j].from), row(pieces[j].to));
                pieces[j].edges.extend(&gone.edges);
                pieces[j].rows.extend(gone.rows.iter().filter(|r| a <= **r && **r <= b));
            }
            pieces.remove(i);
            continue;
        }
        let nodes: BTreeSet<usize> = pieces.iter().map(|p| p.to).filter(|&n| n != start).collect();
        let single = nodes.into_iter().find_map(|n| {
            let into: Vec<usize> = (0..pieces.len()).filter(|&i| pieces[i].to == n).collect();
            let out: Vec<usize> = (0..pieces.len()).filter(|&i| pieces[i].from == n).collect();
            (into.len() == 1 && out.len() == 1 && pieces[into[0]].state == pieces[out[0]].state).then(|| (into[0], out[0]))
        });
        if let Some((a, b)) = single {
            let after = pieces[b].clone();
            pieces[a].to = after.to;
            pieces[a].rows.extend(after.rows);
            pieces[a].edges.extend(after.edges);
            pieces.remove(b);
            continue;
        }
        if whole_region(pieces) { continue; }
        break;
    }
}

/// R5, for paths that cross each other: between a fork and the first node
/// all its paths lead to, one line if every piece is in the same state.
fn whole_region(pieces: &mut Vec<Piece>) -> bool {
    let forks: BTreeSet<usize> = pieces.iter().map(|p| p.from).filter(|&n| pieces.iter().filter(|p| p.from == n).count() > 1).collect();
    for fork in forks {
        let all = reach(pieces, fork, &|_| true);
        let meet = all.iter().copied().filter(|&n| n != fork).filter(|&n| {
            let around = reach(pieces, fork, &|p| p.to != n);
            around.iter().all(|&m| pieces.iter().any(|p| p.from == m))
        }).min_by_key(|&n| (reach(pieces, fork, &|p| p.from != n).len(), n));
        let Some(meet) = meet else { continue };
        let inside: Vec<usize> = (0..pieces.len()).filter(|&i| {
            let p = &pieces[i];
            all.contains(&p.from) && p.from != meet && reach(pieces, p.to, &|_| true).contains(&meet)
        }).collect();
        if inside.len() < 2 || inside.iter().any(|&i| pieces[i].state != pieces[inside[0]].state) { continue; }
        // (Not if another path comes in from outside.)
        let within: BTreeSet<usize> = inside.iter().map(|&i| pieces[i].from).collect();
        if pieces.iter().enumerate().any(|(i, p)| !inside.contains(&i) && p.to != fork && within.contains(&p.to)) { continue; }
        let mut one = pieces[inside[0]].clone();
        (one.from, one.to) = (fork, meet);
        for &i in &inside { one.rows.extend(&pieces[i].rows); one.edges.extend(&pieces[i].edges); }
        for &i in inside.iter().rev() { pieces.remove(i); }
        pieces.push(one);
        return true;
    }
    false
}

/// R6: an end that does nothing to the value is no way of its own: its path
/// shares the line of the one that runs furthest, while they agree.
fn quiet_ends(pieces: &mut Vec<Piece>, row: &dyn Fn(usize) -> usize, acts: &dyn Fn(usize) -> bool) {
    loop {
        let ends: BTreeSet<usize> = pieces.iter().map(|p| p.to).filter(|&n| !pieces.iter().any(|p| p.from == n)).collect();
        let Some(&last) = ends.iter().max_by_key(|&&n| (row(n), n)) else { return };
        let on: BTreeSet<usize> = pieces.iter().map(|p| p.from).filter(|&n| reach(pieces, n, &|_| true).contains(&last)).chain([last]).collect();
        let quiet = pieces.iter().position(|p| {
            if on.contains(&p.to) || !on.contains(&p.from) { return false; }
            let beyond = reach(pieces, p.to, &|_| true);
            pieces.iter().filter(|q| beyond.contains(&q.from)).all(|q| q.state == p.state) && !beyond.iter().any(|&n| acts(n))
                && pieces.iter().any(|q| q.from == p.from && on.contains(&q.to) && q.state == p.state)
        });
        let Some(i) = quiet else { return };
        let mut beyond = reach(pieces, pieces[i].to, &|_| true);
        beyond.retain(|n| !on.contains(n));
        let gone: Vec<Piece> = {
            let (gone, kept) = pieces.drain(..).enumerate().partition::<Vec<_>, _>(|(j, p)| *j == i || beyond.contains(&p.from));
            *pieces = kept.into_iter().map(|x| x.1).collect();
            gone.into_iter().map(|x| x.1).collect()
        };
        for g in gone {
            let (a, b) = (row(g.from), row(g.to));
            for p in pieces.iter_mut().filter(|p| p.state == g.state && row(p.from) < b && a < row(p.to)) {
                p.edges.extend(&g.edges);
                let (from, to) = (row(p.from), row(p.to));
                p.rows.extend(g.rows.iter().filter(|r| from <= **r && **r <= to));
            }
        }
    }
}

/// R7: which pieces show. A state with a value always; one with none only
/// beside another lane, where the paths meet again in a value (a lane that
/// lost it, or hasn't got it yet).
fn shown(pieces: &[Piece]) -> Vec<bool> {
    let value = |p: &Piece| p.state != NOTHING;
    pieces.iter().map(|p| {
        if value(p) { return true; }
        let mut ends = vec![p.to];
        let mut starts = vec![p.from];
        let (mut seen, mut meets, mut leaves) = (BTreeSet::new(), false, false);
        while let Some(n) = ends.pop() {
            if !seen.insert(n) { continue; }
            // A lane with a value ends here too: the paths meet.
            if pieces.iter().any(|q| q.to == n && value(q)) { meets |= pieces.iter().any(|q| q.from == n && value(q)); continue; }
            ends.extend(pieces.iter().filter(|q| q.from == n && !value(q)).map(|q| q.to));
        }
        seen.clear();
        while let Some(n) = starts.pop() {
            if !seen.insert(n) { continue; }
            if pieces.iter().any(|q| q.from == n && value(q)) || pieces.iter().any(|q| q.to == n && value(q))
                || pieces.iter().filter(|q| q.from == n).count() > 1 { leaves = true; continue; }
            starts.extend(pieces.iter().filter(|q| q.to == n).map(|q| q.from));
        }
        meets && leaves
    }).collect()
}

/// R8: lanes. A path goes on in its node's lane; each further way out takes
/// the first free lane to the right. Paths meet in the leftmost lane.
fn place(pieces: &mut [Piece], start: usize, row: &dyn Fn(usize) -> usize) -> BTreeMap<usize, usize> {
    let mut taken: Vec<(usize, usize, usize)> = Vec::new();
    let mut lane: BTreeMap<usize, usize> = BTreeMap::new();
    let mut nodes: BTreeSet<(usize, usize)> = pieces.iter().flat_map(|p| [p.from, p.to]).chain([start]).map(|n| (row(n), n)).collect();
    while let Some((r, n)) = nodes.pop_first() {
        let own = pieces.iter().filter(|p| p.to == n).map(|p| p.lane).min().unwrap_or_else(|| {
            (0..).find(|l| !taken.iter().any(|t| t.0 == *l && t.1 < r && r < t.2)).unwrap_or(0)
        });
        lane.insert(n, own);
        let mut out: Vec<usize> = (0..pieces.len()).filter(|&i| pieces[i].from == n).collect();
        // The path that runs code first is leftmost.
        // (A way that only ends stands to the right of those that go on.)
        let end = |i: usize| reach(pieces, pieces[i].to, &|_| true).into_iter().map(row).max().unwrap_or(0);
        let furthest = out.iter().map(|&i| end(i)).max().unwrap_or(0);
        out.sort_by_key(|&i| (end(i) < furthest, pieces[i].rows.iter().copied().find(|&x| x > r), pieces[i].rows.len()));
        for i in out {
            let to = row(pieces[i].to);
            let l = (own..).find(|l| !taken.iter().any(|t| t.0 == *l && t.1 < to && r < t.2)).unwrap_or(own);
            taken.push((l, r, to));
            pieces[i].lane = l;
        }
    }
    lane
}

fn column(g: &Graph, u: &Unrolled, group: &[usize], row: &[usize], c: &Column) -> Drawn {
    let at = |n: usize| row[n];
    let mut pieces: Vec<Piece> = Vec::new();
    for &(a, b, e) in &u.edges {
        let (from, to) = (group[a], group[b]);
        if from == to { continue; }
        let p = Piece { from, to, state: c.states[e].clone(), rows: BTreeSet::from([row[a], row[b]]), edges: BTreeSet::from([e]), lane: 0 };
        match pieces.iter_mut().find(|q| (q.from, q.to, &q.state) == (from, to, &p.state)) {
            Some(q) => { q.edges.insert(e); }
            None => pieces.push(p),
        }
    }
    // Marks by row node; one mark per kind.
    let mut marks: BTreeMap<usize, BTreeSet<String>> = BTreeMap::new();
    let mut spurs: BTreeSet<usize> = BTreeSet::new();
    let known: BTreeSet<usize> = u.nodes.iter().map(|n| n.0).collect();
    // (What happens to an empty slot is no event: a scope's end after a move.)
    let held: BTreeSet<usize> = u.edges.iter().filter(|e| c.states[e.2] != NOTHING).flat_map(|e| [e.0, e.1]).collect();
    for m in c.marks.iter().filter(|m| known.contains(&m.node)) {
        for (n, &(orig, jump)) in u.nodes.iter().enumerate() {
            if orig != m.node || !held.contains(&n) || u.kinds[n].1 == Kind::Silent && g.nodes[orig].kind != Kind::Silent { continue; }
            marks.entry(group[n]).or_default().insert(m.what.clone());
            if jump.is_some() && matches!(m.what.as_str(), "drop" | "scope") { spurs.insert(group[n]); }
        }
    }
    let start = group[0];
    // A path that ends on a row others go on from, and drops the value there.
    let ends_here = |n: usize| spurs.contains(&n) && c.needs_drop;
    share(&mut pieces, start, &at);
    quiet_ends(&mut pieces, &at, &|n| marks.get(&n).is_some_and(|m| m.contains("move") || c.needs_drop && (m.contains("drop") || m.contains("never"))));
    share(&mut pieces, start, &at);
    let show = shown(&pieces);
    let mut kept: Vec<Piece> = pieces.into_iter().zip(show).filter(|(_, s)| *s).map(|(p, _)| p).collect();
    // (A fork of which only one way shows is none.)
    share(&mut kept, usize::MAX, &at);
    let lane = place(&mut kept, start, &at);
    let mut dots: BTreeMap<usize, Dot> = BTreeMap::new();
    let nodes: BTreeSet<usize> = kept.iter().flat_map(|p| [p.from, p.to]).chain(marks.keys().copied()).collect();
    for n in nodes {
        let what = marks.get(&n).cloned().unwrap_or_default();
        let on_line = lane.get(&n).copied().or_else(|| kept.iter()
            .filter(|p| at(p.from) < at(n) && at(n) < at(p.to) && p.rows.contains(&at(n))).map(|p| p.lane).min())
            .or_else(|| kept.iter().filter(|p| at(p.from) < at(n) && at(n) < at(p.to)).map(|p| p.lane).min());
        let structure = kept.iter().any(|p| p.from == n || p.to == n);
        let scope_only = what.iter().all(|w| w == "scope");
        if !structure && (scope_only || what.is_empty()) { continue; }
        let lane = on_line.unwrap_or(0);
        // (Its own lane goes on past the row on which that path ends.)
        let spur = ends_here(n) && kept.iter().any(|p| p.lane == lane && p.state != NOTHING && at(p.from) <= at(n) && at(n) < at(p.to));
        dots.insert(n, Dot { node: n, row: at(n), what, lane, spur });
    }
    let mut valued = 0;
    let mut unlined = Vec::new();
    for &(a, b, e) in u.edges.iter().filter(|x| group[x.0] != group[x.1] && c.states[x.2] != NOTHING) {
        valued += 1;
        if !kept.iter().any(|p| p.edges.contains(&e) && p.state == c.states[e]) { unlined.push(format!("L{}-{} {}", row[a], row[b], c.states[e])); }
    }
    let lanes = kept.iter().map(|p| p.lane + 1).max().unwrap_or(1);
    let rows = kept.iter().flat_map(|p| [p.from, p.to]).chain(dots.keys().copied()).map(|n| (n, at(n))).collect();
    Drawn { name: c.name.clone(), writable: c.writable, pieces: kept, dots: dots.into_values().collect(), lanes, rows, valued, unlined }
}

pub(crate) fn draw(g: &Graph) -> Vec<Drawn> {
    let mut u = unroll(g);
    // The state a function starts with comes in from above its first row.
    let first = g.source.first().map_or(1, |s| s.0);
    let e = g.edges.len();
    let n = u.nodes.len();
    u.nodes.push((g.start, None));
    u.kinds.push((first, Kind::Meet));
    u.edges.push((n, 0, e));
    // (Node 0 is the start everywhere: swap it in.)
    let swap = |x: usize| if x == 0 { n } else if x == n { 0 } else { x };
    u.nodes.swap(0, n);
    u.kinds.swap(0, n);
    for e in &mut u.edges { (e.0, e.1) = (swap(e.0), swap(e.1)); }
    // Parameters stand on the first row.
    u.kinds[0] = (first, Kind::Code);
    let row = rows(g, &u);
    let group = contract(&u, &row);
    g.columns.iter().map(|c| {
        let mut c = c.clone();
        c.states.push(c.enters.clone());
        column(g, &u, &group, &row, &c)
    }).collect()
}

/// Whether a path between two rows only waits: another lane runs code there.
pub(crate) fn waits(d: &Drawn, p: &Piece, above: usize, below: usize) -> bool {
    below > above + 1 && d.pieces.iter().any(|q| !std::ptr::eq(p, q) && q.lane != p.lane && q.rows.iter().any(|&r| above < r && r < below))
}

// ---------------------------------------------------------------- as text

pub(crate) fn to_text(drawn: &[Drawn]) -> String {
    let mut out = String::new();
    for d in drawn {
        let _ = writeln!(out, "{} ({} edges with a value, {} without a line{})", d.name, d.valued, d.unlined.len(),
            d.unlined.iter().map(|e| format!("; {e}")).collect::<String>());
        let mut pieces: Vec<&Piece> = d.pieces.iter().collect();
        pieces.sort_by_key(|p| (d.rows[&p.from], p.lane));
        for p in pieces {
            let _ = writeln!(out, "  L{}-{} lane {} {} over {:?}", d.rows[&p.from], d.rows[&p.to], p.lane, p.state, p.rows);
        }
        for x in &d.dots { let _ = writeln!(out, "  dot L{} lane {} {:?}{}", x.row, x.lane, x.what, if x.spur { " spur" } else { "" }); }
    }
    out
}

impl Graph {
    pub(crate) fn to_text(&self) -> String {
        let mut out = format!("B\t{}\t{}\n", self.start, self.name);
        for (r, s) in &self.source { let _ = writeln!(out, "S\t{r}\t{}", s.trim_end_matches('\n')); }
        for n in &self.nodes { let _ = writeln!(out, "N\t{}\t{}\t{:?}\t{}", n.row, n.loop_end, n.kind, n.label); }
        for (a, b, back) in &self.edges { let _ = writeln!(out, "E\t{a}\t{b}\t{}", u8::from(*back)); }
        for j in &self.jumps { let _ = writeln!(out, "J\t{j}"); }
        for (n, j) in &self.tails { let _ = writeln!(out, "T\t{n}\t{j}"); }
        for c in &self.columns {
            let _ = writeln!(out, "C\t{}\t{}\t{}\t{}\t{}", c.name, u8::from(c.needs_drop), u8::from(c.writable), c.enters, c.states.join(" "));
            for m in &c.marks { let _ = writeln!(out, "M\t{}\t{}", m.node, m.what); }
        }
        out
    }

    #[allow(dead_code)] // (The command-line driver reads it back.)
    pub(crate) fn from_text(text: &str) -> Option<Graph> {
        let mut g = Graph::default();
        for line in text.lines() {
            let f: Vec<&str> = line.split('\t').collect();
            let n = |i: usize| f.get(i).and_then(|x| x.parse::<usize>().ok());
            match f[0] {
                "B" => { g.start = n(1)?; g.name = f[2].to_owned(); }
                "S" => g.source.push((n(1)?, f[2..].join("\t"))),
                "N" => g.nodes.push(Node { row: n(1)?, loop_end: n(2)?, label: f[4].to_owned(),
                    kind: match f[3] { "Code" => Kind::Code, "ScopeEnd" => Kind::ScopeEnd, "Meet" => Kind::Meet, _ => Kind::Silent } }),
                "E" => g.edges.push((n(1)?, n(2)?, f[3] == "1")),
                "T" => g.tails.push((n(1)?, n(2)?)),
                "J" => g.jumps.push(n(1)?),
                "C" => g.columns.push(Column { name: f[1].to_owned(), needs_drop: f[2] == "1", writable: f[3] == "1", enters: f[4].to_owned(),
                    states: f[5].split(' ').map(str::to_owned).collect(), marks: Vec::new() }),
                "M" => g.columns.last_mut()?.marks.push(Mark { node: n(1)?, what: f[2].to_owned() }),
                _ => return None,
            }
        }
        Some(g)
    }
}
