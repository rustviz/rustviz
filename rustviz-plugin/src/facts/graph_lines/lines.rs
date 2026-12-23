//! The rules: from a body's graph to the lines of each column. Nothing here
//! knows rustc, and no rule asks which Rust construct is written somewhere.
use super::rows::{order, rows, unroll, Kind, Unrolled};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write;

#[derive(Clone, Debug)]
pub(crate) struct Node { pub row: usize, pub loop_end: usize, pub kind: Kind, pub label: String }
#[derive(Clone, Debug)]
pub(crate) struct Mark { pub node: usize, pub what: String,
    /// It is only the answer for the exit on this row, where several share
    /// the instruction.
    pub exit: Option<usize> }
#[derive(Clone, Debug)]
pub(crate) struct Column {
    pub name: String,
    /// Which column of today's drawing it is, and its places.
    pub hash: u64,
    pub places: String,
    /// `own`, `ref` (`&`) or `mut` (`&mut`).
    pub reference: String,
    pub needs_drop: bool,
    pub writable: bool,
    /// The state the function starts with.
    pub enters: String,
    /// It is there from the start: a parameter, a `static`.
    pub given: bool,
    /// Per edge of the graph.
    pub states: Vec<String>,
    pub marks: Vec<Mark>,
}
#[derive(Clone, Debug, Default)]
pub(crate) struct Graph {
    pub name: String,
    /// The function's own number.
    pub body: usize,
    /// Row, the number the page prints on it, text.
    pub source: Vec<(usize, usize, String)>,
    pub nodes: Vec<Node>,
    /// From, to, and whether it goes back to a loop's start.
    pub edges: Vec<(usize, usize, bool)>,
    /// Per edge: no path runs it, only the borrow checker goes through.
    pub dead: Vec<bool>,
    pub start: usize,
    /// The jumps, and with each the scope ends run on its way out.
    pub jumps: Vec<usize>,
    /// Where a failed `assert!` ends. That way isn't told.
    pub fails: Vec<usize>,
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
    /// The row nodes it passes at which something happens to the variable.
    pub passes: BTreeSet<usize>,
    pub lane: usize,
}
#[derive(Clone, Debug)]
pub(crate) struct Dot { pub node: usize, pub row: usize, pub what: BTreeSet<String>, pub lane: usize, pub spur: bool,
    /// Whether the value is dropped here, on the ways that go on or end at
    /// the dot itself, and on those that end at its tick.
    pub falls: Falls, pub tick_falls: Falls,
    /// The nodes of the graph it stands for: what runs on its row, one after
    /// the other.
    pub nodes: BTreeSet<usize>,
    /// Which of its column's marks it stands for.
    pub marks: BTreeSet<usize>,
    /// Only code that never runs stands here.
    pub unrun: bool }
/// On which of the ways through a dot something is dropped.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Falls { #[default] Never, Sometimes, Always }

#[derive(Clone, Debug, Default)]
pub(crate) struct Drawn {
    pub name: String,
    pub hash: u64,
    pub reference: String,
    pub writable: bool,
    pub pieces: Vec<Piece>,
    pub dots: Vec<Dot>,
    pub lanes: usize,
    /// The rows on which some path runs code.
    pub code: BTreeSet<usize>,
    /// Per node a line starts at, the rows all of whose code ran before it.
    pub before: BTreeMap<usize, BTreeSet<usize>>,
    /// Row of each row node.
    pub rows: BTreeMap<usize, usize>,
    /// The rows each edge of the graph leaves from as drawn. (Several: a
    /// loop's start is drawn at its end too.)
    pub leaves: BTreeMap<usize, BTreeSet<usize>>,
    /// Edges between two rows with a value on them, and those of them that
    /// no piece in their state stands for.
    pub valued: usize,
    pub unlined: Vec<String>,
}

pub(crate) const NOTHING: &str = "-";
/// Marks a state in code that never runs.
pub(crate) const UNRUN: char = '!';

/// The state itself, whether its code runs or not.
pub(crate) fn seen(state: &str) -> &str { state.trim_start_matches(UNRUN) }
fn value(state: &str) -> bool { seen(state) != NOTHING }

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

/// Another way from a piece's start to its end, all in its state. (A path
/// that runs can stand for one that never does, not the other way round.)
fn other_way(pieces: &[Piece], i: usize) -> Option<Vec<usize>> {
    let p = &pieces[i];
    let mut by: BTreeMap<usize, usize> = BTreeMap::new();
    let mut work = vec![p.from];
    while let Some(n) = work.pop() {
        for (j, q) in pieces.iter().enumerate() {
            if j == i || q.from != n || q.state != p.state && q.state != seen(&p.state) || by.contains_key(&q.to) { continue; }
            by.insert(q.to, j);
            work.push(q.to);
        }
    }
    let mut way = Vec::new();
    let mut n = p.to;
    while n != p.from { let &j = by.get(&n)?; way.push(j); n = pieces[j].from; }
    Some(way)
}

/// What happens to the variable, and which two of these nodes exclude each
/// other: no line leads over both, since it would read "first this, then that".
struct Events<'a> { event: &'a dyn Fn(usize) -> bool, exclude: &'a dyn Fn(usize, usize) -> bool }

impl Events<'_> {
    /// The events on some pieces, but for those at the ends of the whole.
    fn on(&self, pieces: &[Piece], of: &[usize], but: &[usize]) -> BTreeSet<usize> {
        of.iter().flat_map(|&i| pieces[i].passes.iter().copied().chain([pieces[i].from, pieces[i].to])).filter(|n| !but.contains(n) && (self.event)(*n)).collect()
    }

    fn apart(&self, a: &BTreeSet<usize>, b: &BTreeSet<usize>) -> bool { a.iter().any(|&x| b.iter().any(|&y| (self.exclude)(x, y))) }
}

/// R5: two paths share a line while they agree and nothing happens on two
/// of them that exclude each other. Repeats until nothing changes: a node with one way in and one
/// way out in the same state is no fork; a piece is no line of its own where
/// another way in the same state leads from its start to its end.
fn share(pieces: &mut Vec<Piece>, start: usize, row: &dyn Fn(usize) -> usize, events: &Events<'_>) {
    loop {
        // (Longest first: the way over the rows stays.)
        pieces.sort_by_key(|p| (std::cmp::Reverse(row(p.to) - row(p.from)), p.rows.len(), p.from, p.to));
        if let Some((i, way)) = (0..pieces.len()).find_map(|i| {
            let way = other_way(pieces, i)?;
            let ends = [pieces[i].from, pieces[i].to];
            (!events.apart(&events.on(pieces, &[i], &ends), &events.on(pieces, &way, &ends))).then_some((i, way))
        }) {
            // What it stood for, the other way stands for from now on.
            let gone = pieces[i].clone();
            // (What happens on it, the first of them passes that has its row.)
            if let Some(&j) = way.iter().find(|&&j| gone.passes.iter().all(|&n| row(pieces[j].from) <= row(n) && row(n) <= row(pieces[j].to))).or(way.first()) { pieces[j].passes.extend(&gone.passes); }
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
            pieces[a].passes.extend(after.passes);
            if (events.event)(after.from) { pieces[a].passes.insert(after.from); }
            pieces.remove(b);
            continue;
        }
        if whole_region(pieces, events) { continue; }
        break;
    }
}

/// R5, for paths that cross each other: between a fork and the first node
/// all its paths lead to, one line if every piece is in the same state (and
/// no two events exclude each other).
fn whole_region(pieces: &mut Vec<Piece>, events: &Events<'_>) -> bool {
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
        let inner = events.on(pieces, &inside, &[fork, meet]);
        if events.apart(&inner, &inner) { continue; }
        let mut one = pieces[inside[0]].clone();
        (one.from, one.to) = (fork, meet);
        one.passes.extend(&inner);
        for &i in &inside { one.passes.extend(&pieces[i].passes); one.rows.extend(&pieces[i].rows); one.edges.extend(&pieces[i].edges); }
        for &i in inside.iter().rev() { pieces.remove(i); }
        pieces.push(one);
        return true;
    }
    false
}

/// R6: an end on which nothing happens to the variable (and the value neither
/// leaves nor is dropped: `goes`) is no way of its own: its path
/// shares the line of the one that runs furthest, while they agree.
fn quiet_ends(pieces: &mut Vec<Piece>, row: &dyn Fn(usize) -> usize, events: &Events<'_>, goes: &dyn Fn(usize) -> bool) {
    loop {
        let ends: BTreeSet<usize> = pieces.iter().map(|p| p.to).filter(|&n| !pieces.iter().any(|p| p.from == n)).collect();
        let Some(&last) = ends.iter().max_by_key(|&&n| (row(n), n)) else { return };
        let on: BTreeSet<usize> = pieces.iter().map(|p| p.from).filter(|&n| reach(pieces, n, &|_| true).contains(&last)).chain([last]).collect();
        let quiet = pieces.iter().position(|p| {
            if on.contains(&p.to) || !on.contains(&p.from) { return false; }
            let beyond = reach(pieces, p.to, &|_| true);
            // (The line it shares has to go on in its state for as long.)
            let until = beyond.iter().map(|&n| row(n)).max().unwrap_or(0);
            let beside = reach(pieces, p.from, &|q| q.state == p.state && on.contains(&q.to));
            beside.iter().any(|&n| row(n) >= until) && pieces.iter().filter(|q| beyond.contains(&q.from)).all(|q| q.state == p.state) && !beyond.iter().chain(&p.passes).any(|&n| goes(n)) && !pieces.iter().filter(|q| beyond.contains(&q.from)).flat_map(|q| &q.passes).any(|&n| goes(n)) && {
                let of = |from: &BTreeSet<usize>, all: bool| (0..pieces.len()).filter(|&j| from.contains(&pieces[j].from) && (all || on.contains(&pieces[j].to))).collect::<Vec<_>>();
                let mut own = events.on(pieces, &of(&beyond, true), &[p.from]);
                own.extend(p.passes.iter().chain([&p.to]).filter(|&&n| (events.event)(n)));
                !events.apart(&own, &events.on(pieces, &of(&reach(pieces, p.from, &|q| on.contains(&q.to)), false), &[p.from]))
            }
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
                p.passes.extend(g.passes.iter().chain([&g.to]).filter(|&&n| (from..=to).contains(&row(n)) && (events.event)(n)));
                p.rows.extend(g.rows.iter().filter(|r| from <= **r && **r <= to));
            }
        }
    }
}

/// R7: which pieces show. A state with a value always; one with none only
/// from a fork on, and only if it meets a path with a value and the place may
/// have one after that (or is dropped there if it has: `in_doubt`), or gets a
/// new one before.
fn shown(pieces: &[Piece], in_doubt: &dyn Fn(usize) -> bool) -> Vec<bool> {
    let has = |p: &Piece| value(&p.state);
    let from = |n: usize| pieces.iter().filter(move |q| q.from == n);
    let to = |n: usize| pieces.iter().filter(move |q| q.to == n);
    pieces.iter().map(|p| {
        if has(p) { return true; }
        let (mut done, mut work, mut meets, mut doubt) = (BTreeSet::new(), vec![p.to], false, false);
        while let Some(n) = work.pop() {
            if !done.insert(n) { continue; }
            if to(n).any(has) { doubt |= in_doubt(n); meets |= from(n).any(|q| seen(&q.state).starts_with("maybe")); continue; }
            work.extend(from(n).filter(|q| !has(q)).map(|q| q.to));
        }
        let (mut done, mut work, mut leaves, mut had) = (BTreeSet::new(), vec![p.from], false, false);
        while let Some(n) = work.pop() {
            if !done.insert(n) { continue; }
            had |= to(n).any(has);
            if to(n).any(has) || from(n).any(has) || from(n).count() > 1 { leaves = true; continue; }
            work.extend(to(n).map(|q| q.from));
        }
        // (Or it gets a new one on that way: a lane begins where the line of the
        // old value parts, not out of nothing.)
        let anew = || {
            let (mut done, mut work) = (BTreeSet::new(), vec![p.to]);
            while let Some(n) = work.pop() { if done.insert(n) { if from(n).any(has) { if !to(n).any(has) { return true; } continue; } work.extend(from(n).map(|q| q.to)); } }
            false
        };
        meets && leaves || doubt && had || from(p.from).any(has) && to(p.from).any(has) && anew()
    }).collect()
}

/// R8: lanes. The path that goes on furthest stays in its lane, and paths
/// meet in the lane that was there first. Every other way out gets a lane to
/// the right, the short ones nearest, so that lanes don't cross.
fn place(pieces: &mut [Piece], start: usize, row: &dyn Fn(usize) -> usize) -> BTreeMap<usize, usize> {
    struct Way { from: usize, to: usize, first: usize, depth: usize, parent: Option<usize>, lane: usize }
    let mut ways: Vec<Way> = Vec::new();
    let mut way_of: BTreeMap<usize, usize> = BTreeMap::new();
    let mut of_piece: Vec<usize> = vec![0; pieces.len()];
    let nodes: BTreeSet<(usize, usize)> = pieces.iter().flat_map(|p| [p.from, p.to]).chain([start]).map(|n| (row(n), n)).collect();
    for (r, n) in nodes {
        let arrives = (0..pieces.len()).filter(|&i| pieces[i].to == n).map(|i| of_piece[i]).min_by_key(|&w| (ways[w].depth, w));
        let own = arrives.unwrap_or_else(|| {
            ways.push(Way { from: r, to: r, first: r, depth: 0, parent: None, lane: 0 });
            ways.len() - 1
        });
        way_of.insert(n, own);
        let end = |i: usize| reach(pieces, pieces[i].to, &|_| true).into_iter().map(row).max().unwrap_or(0);
        let mut out: Vec<usize> = (0..pieces.len()).filter(|&i| pieces[i].from == n).collect();
        let furthest = out.iter().map(|&i| end(i)).max().unwrap_or(0);
        let code = |i: usize| pieces[i].rows.iter().copied().find(|&x| x > r).unwrap_or(usize::MAX);
        // (Where several go on as far, the one whose code comes first; never
        // the one no path runs.)
        out.sort_by_key(|&i| (pieces[i].state.starts_with(UNRUN), end(i) < furthest, code(i), pieces[i].rows.len()));
        for (k, &i) in out.iter().enumerate() {
            of_piece[i] = if k == 0 { own } else {
                ways.push(Way { from: r, to: r, first: code(i), depth: ways[own].depth + 1, parent: Some(own), lane: 0 });
                ways.len() - 1
            };
            let w = &mut ways[of_piece[i]];
            w.to = w.to.max(row(pieces[i].to));
        }
    }
    let mut order: Vec<usize> = (0..ways.len()).collect();
    // (What begins by itself, in the order it begins.)
    order.sort_by_key(|&w| (ways[w].depth, if ways[w].depth == 0 { ways[w].from } else { ways[w].to - ways[w].from }, ways[w].first, w));
    let mut taken: Vec<(usize, usize, usize)> = Vec::new();
    for w in order {
        let (from, to) = (ways[w].from, ways[w].to);
        let least = ways[w].parent.map_or(0, |p| ways[p].lane + 1);
        let lane = (least..).find(|l| !taken.iter().any(|t| t.0 == *l && t.1 < to && from < t.2)).unwrap_or(least);
        taken.push((lane, from, to));
        ways[w].lane = lane;
    }
    for (p, w) in pieces.iter_mut().zip(of_piece) { p.lane = ways[w].lane; }
    way_of.into_iter().map(|(n, w)| (n, ways[w].lane)).collect()
}

/// The column's state on each edge as its own paths have it. MIR joins paths
/// that are drawn apart (the drops several `return`s share), and says there
/// what holds for all of them together: a value that no path here brought
/// isn't here, and one that every path here has isn't in doubt.
fn on_own_paths(g: &Graph, u: &Unrolled, c: &Column) -> Vec<String> {
    let mut states: Vec<String> = u.edges.iter().map(|x| c.states[x.2].clone()).collect();
    let (into, out) = (&u.into, &u.out);
    let heads: BTreeSet<usize> = g.edges.iter().filter(|x| x.2).map(|x| x.1).collect();
    let mut all: Vec<BTreeSet<&str>> = vec![BTreeSet::new(); g.nodes.len()];
    for (e, x) in g.edges.iter().enumerate() { all[x.1].insert(&c.states[e]); }
    all[g.start].insert(&c.enters);
    let acts: BTreeSet<usize> = c.marks.iter().filter(|m| matches!(m.what.as_str(), "init" | "move" | "part" | "drop" | "drop-if" | "scope")).map(|m| m.node).collect();
    let pairs: Vec<(usize, usize)> = u.edges.iter().map(|x| (x.0, x.1)).collect();
    for n in order(u.nodes.len(), &pairs) {
        let (node, here) = (u.nodes[n].0, into[n].iter().map(|&i| states[i].clone()).collect::<BTreeSet<_>>());
        // (All paths MIR knows come this way: it is right, but for parts. Each
        // of two parts may be gone while no path took both; and where every
        // path took all of its own variant, nothing is left, whatever another
        // variant would have.)
        // (A loop's start also has what a later pass brings.)
        if heads.contains(&node) && into[n].iter().any(|&i| !g.edges.get(u.edges[i].2).is_some_and(|x| x.2)) { continue; }
        let apart = here.iter().map(String::as_str).collect::<BTreeSet<_>>() != all[node];
        if here.is_empty() || !apart && here.iter().any(|s| !s.starts_with("partly")) && here.iter().any(|s| s != NOTHING) { continue; }
        for &i in &out[n] {
            let refused = matches!(states[i].as_str(), "barred" | "counted");
            let unsure = states[i].starts_with("maybe") || refused;
            if here.iter().all(|s| s == NOTHING) { if unsure || all[node].contains(states[i].as_str()) && !all[node].contains(NOTHING) { states[i] = NOTHING.to_owned(); } }
            else if let (true, false, Some(only)) = (unsure && !refused, acts.contains(&node), (here.len() == 1).then(|| here.first()).flatten()) { states[i] = only.clone(); }
        }
    }
    states
}

/// R1 holds along a line: where one begins, nothing stands above it, so it
/// begins on the row its value is written on, whatever ran further down.
fn beginnings(u: &Unrolled, group: &[usize], row: &[usize], states: &[String], c: &Column) -> BTreeMap<usize, usize> {
    let arrives: BTreeSet<usize> = u.edges.iter().zip(states).filter(|(x, s)| value(s) && group[x.0] != group[x.1]).map(|(x, _)| group[x.1]).collect();
    let stores: BTreeSet<usize> = c.marks.iter().filter(|m| m.what == "init").map(|m| m.node).collect();
    let mut out: BTreeMap<usize, usize> = BTreeMap::new();
    for (n, &(node, jump)) in u.nodes.iter().enumerate() {
        let (own, kind) = u.kinds[n];
        if kind == Kind::Code && jump.is_none() && own < row[n] && stores.contains(&node) && !arrives.contains(&group[n]) {
            out.entry(group[n]).and_modify(|r| *r = own.min(*r)).or_insert(own);
        }
    }
    out
}

fn column(g: &Graph, u: &Unrolled, group: &[usize], row: &[usize], c: &Column) -> Drawn {
    let states = on_own_paths(g, u, c);
    let begins = beginnings(u, group, row, &states, c);
    let at = |n: usize| begins.get(&group[n]).copied().unwrap_or(row[n]);
    let mut pieces: Vec<Piece> = Vec::new();
    for (&(a, b, e), state) in u.edges.iter().zip(&states) {
        let (from, to) = (group[a], group[b]);
        // (Nothing leads to a beginning.)
        if from == to || begins.contains_key(&to) { continue; }
        let state = if g.dead.get(e) == Some(&true) { format!("{UNRUN}{state}") } else { state.clone() };
        let p = Piece { from, to, state, rows: BTreeSet::from([at(a), at(b)]), edges: BTreeSet::from([e]), passes: BTreeSet::new(), lane: 0 };
        match pieces.iter_mut().find(|q| (q.from, q.to, &q.state) == (from, to, &p.state)) {
            Some(q) => { q.edges.insert(e); }
            None => pieces.push(p),
        }
    }
    // Marks by row node; one mark per kind.
    let mut marks: BTreeMap<usize, BTreeSet<String>> = BTreeMap::new();
    let mut spurs: BTreeSet<usize> = BTreeSet::new();
    let mut leaves_by: BTreeSet<usize> = BTreeSet::new();
    let known: BTreeSet<usize> = u.nodes.iter().map(|n| n.0).collect();
    // (An empty slot's end is no event: a scope's end after a move. What
    // comes and goes within a row still is one.)
    let held: BTreeSet<usize> = u.edges.iter().zip(&states).filter(|(_, s)| *s != NOTHING).flat_map(|(e, _)| [e.0, e.1]).collect();
    // (What a loop's test does is told where it is written, not again at the
    // loop's end.)
    let again = |n: usize| u.copies.contains(&n);
    let mut of: BTreeMap<usize, BTreeSet<usize>> = BTreeMap::new();
    for (i, m) in c.marks.iter().enumerate().filter(|(_, m)| known.contains(&m.node)) {
        // (Not the entry, which only stands for the way in.)
        for (n, &(orig, _)) in u.nodes.iter().enumerate().skip(1) {
            let gone = !held.contains(&n) && (matches!(m.what.as_str(), "scope" | "never" | "test") || m.what.starts_with("drop") && !held.is_empty());
            if orig != m.node || gone || again(n) { continue; }
            marks.entry(group[n]).or_default().insert(m.what.clone());
            of.entry(group[n]).or_default().insert(i);
        }
    }
    let start = group[0];
    if value(&c.enters) || c.given { marks.entry(start).or_default().insert("param".to_owned()); }
    // A path on which the value ends at a dot, given away, dropped, or with
    // the path itself (a jump, a call that never returns): the line of the
    // others may go on. (Not if the path has a value again on that row.)
    let ends: BTreeSet<usize> = c.marks.iter().filter(|m| matches!(m.what.as_str(), "never" | "move" | "part" | "drop" | "drop-if")).map(|m| m.node).collect();
    let here = |s: &String| value(s) && s != "soon";
    for (n, &(orig, jump)) in u.nodes.iter().enumerate().skip(1) {
        if again(n) || !(jump.is_some() || ends.contains(&orig)) || !u.into[n].iter().any(|&i| here(&states[i])) { continue; }
        let (mut seen, mut work, mut goes_on) = (BTreeSet::from([n]), vec![n], false);
        while let Some(m) = work.pop() {
            for (x, s) in u.out[m].iter().map(|&i| (&u.edges[i], &states[i])) {
                if here(s) { goes_on = true; } else if group[x.1] == group[n] && seen.insert(x.1) { work.push(x.1); }
            }
        }
        if !goes_on { spurs.insert(group[n]); if jump.is_some() { leaves_by.insert(group[n]); } }
    }
    for &n in &spurs { marks.entry(n).or_default().insert("end".to_owned()); }
    let event = |n: usize| marks.get(&n).is_some_and(|m| m.iter().any(|w| match w.as_str() { "param" | "scope" | "end" => false, "never" => c.needs_drop, _ => true }));
    // (Around a loop both can come first. Out of it only one can.)
    let forward = |a: usize, b: usize| { let mut met = BTreeSet::from([a]); let mut work = vec![a];
        while let Some(n) = work.pop() { for x in u.edges.iter().filter(|x| group[x.0] == n) { if group[x.1] == b { return true; } if met.insert(group[x.1]) { work.push(group[x.1]); } } } false };
    let later = |a: usize, b: usize| { let of = |n: usize| (0..group.len()).filter(|&m| group[m] == n).map(|m| u.nodes[m].0).collect::<BTreeSet<_>>();
        let (mut met, to) = (of(a), of(b)); let mut work: Vec<usize> = met.iter().copied().collect();
        while let Some(n) = work.pop() { if to.contains(&n) { return true; } for (_, x) in g.edges.iter().enumerate().filter(|(e, x)| x.0 == n && g.dead.get(*e) != Some(&true)) { if met.insert(x.1) { work.push(x.1); } } } false };
    let known: std::cell::RefCell<BTreeMap<(usize, usize), bool>> = Default::default();
    let exclude = |a: usize, b: usize| {
        let (up, low) = if (at(a), a) <= (at(b), b) { (a, b) } else { (b, a) };
        if up == low { return false; }
        if let Some(&x) = known.borrow().get(&(up, low)) { return x; }
        let x = !forward(up, low) && !forward(low, up) && !(later(up, low) && !later(low, up));
        known.borrow_mut().insert((up, low), x);
        x
    };
    let events = Events { event: &event, exclude: &exclude };
    share(&mut pieces, start, &at, &events);
    let goes = |n: usize| marks.get(&n).is_some_and(|m| m.contains("move") || m.contains("part") || c.needs_drop && (m.contains("drop") || m.contains("drop-if") || m.contains("never")));
    quiet_ends(&mut pieces, &at, &events, &goes);
    share(&mut pieces, start, &at, &events);
    let show = shown(&pieces, &|n| c.needs_drop && marks.get(&n).is_some_and(|m| m.contains("drop-if")));
    let mut kept: Vec<Piece> = pieces.into_iter().zip(show).filter(|(_, s)| *s).map(|(p, _)| p).collect();
    // (A fork of which only one way shows is none.)
    share(&mut kept, usize::MAX, &at, &events);
    let lane = place(&mut kept, start, &at);
    let mut dots: BTreeMap<usize, Dot> = BTreeMap::new();
    let run: BTreeSet<usize> = u.edges.iter().filter(|x| g.dead.get(x.2) != Some(&true)).flat_map(|x| [group[x.0], group[x.1]]).collect();
    let nodes: BTreeSet<usize> = kept.iter().flat_map(|p| [p.from, p.to]).chain(marks.keys().copied()).collect();
    for n in nodes {
        let what = marks.get(&n).cloned().unwrap_or_default();
        let on_line = lane.get(&n).copied().or_else(|| kept.iter().find(|p| p.passes.contains(&n)).map(|p| p.lane)).or_else(|| kept.iter()
            .filter(|p| at(p.from) < at(n) && at(n) < at(p.to) && p.rows.contains(&at(n))).map(|p| p.lane).min())
            .or_else(|| kept.iter().filter(|p| at(p.from) < at(n) && at(n) < at(p.to)).map(|p| p.lane).min());
        let structure = kept.iter().any(|p| p.from == n || p.to == n);
        let scope_only = what.iter().all(|w| w == "scope");
        if !structure && (scope_only || what.is_empty()) { continue; }
        let lane = on_line.unwrap_or(0);
        // (Its own lane goes on past the row on which that path ends.)
        // (And no line of its own waits for it: a value that moved away has its
        // arrow. One that a way out ends with has only this.)
        let waits = !leaves_by.contains(&n) && kept.iter().any(|p| p.from == n && !value(&p.state));
        let spur = spurs.contains(&n) && !waits && kept.iter().any(|p| p.lane == lane && value(&p.state) && at(p.from) <= at(n) && at(n) < at(p.to));
        let mut near = kept.iter().filter(|p| p.from == n || p.to == n).peekable();
        let unrun = near.peek().is_some() && near.all(|p| p.state.starts_with(UNRUN)) || !structure && !run.contains(&n);
        let (falls, tick_falls) = falls(g, u, group, &states, c, n, spur);
        dots.insert(n, Dot { node: n, row: at(n), what, lane, spur, falls, tick_falls, nodes: (0..group.len()).filter(|&m| group[m] == n).map(|m| u.nodes[m].0).collect(),
            marks: of.remove(&n).unwrap_or_default(), unrun });
    }
    let mut leaves: BTreeMap<usize, BTreeSet<usize>> = BTreeMap::new();
    for &(a, _, e) in &u.edges { leaves.entry(e).or_default().insert(at(a)); }
    let mut valued = 0;
    let mut unlined = Vec::new();
    for (&(a, b, e), state) in u.edges.iter().zip(&states).filter(|(x, s)| group[x.0] != group[x.1] && *s != NOTHING) {
        valued += 1;
        if !kept.iter().any(|p| p.edges.contains(&e) && seen(&p.state) == state) { unlined.push(format!("L{}-{} {state}", at(a), at(b))); }
    }
    let code: BTreeSet<usize> = u.kinds.iter().zip(row).filter(|(k, _)| k.1 == Kind::Code).map(|(_, &r)| r).collect();
    // (A call over several rows starts above what it is made of.)
    let before = kept.iter().map(|p| p.from).collect::<BTreeSet<_>>().into_iter().map(|from| {
        let mut seen: BTreeSet<usize> = (0..group.len()).filter(|&n| group[n] == from).collect();
        let mut work: Vec<usize> = seen.iter().copied().collect();
        while let Some(n) = work.pop() { for &e in &u.into[n] { let p = u.edges[e].0; if seen.insert(p) { work.push(p); } } }
        let is_code = |n: &usize| u.kinds[*n].1 == Kind::Code;
        let mut rows: BTreeSet<usize> = seen.iter().filter(|n| is_code(n)).map(|&n| row[n]).collect();
        for n in (0..group.len()).filter(|n| is_code(n) && !seen.contains(n)) { rows.remove(&row[n]); }
        (from, rows)
    }).collect();
    let lanes = kept.iter().map(|p| p.lane + 1).max().unwrap_or(1);
    let rows = kept.iter().flat_map(|p| [p.from, p.to]).chain(dots.keys().copied()).map(|n| (n, at(n))).collect();
    Drawn { name: c.name.clone(), hash: c.hash, reference: c.reference.clone(), writable: c.writable, code, before, pieces: kept, dots: dots.into_values().collect(), lanes, rows, leaves, valued, unlined }
}

/// What becomes of the value on the ways through a dot: each way that goes on
/// or ends there counts once, by the most that is dropped on it.
fn falls(g: &Graph, u: &Unrolled, group: &[usize], states: &[String], c: &Column, dot: usize, ticks: bool) -> (Falls, Falls) {
    if !c.needs_drop { return (Falls::Never, Falls::Never); }
    // (A way that never runs isn't counted, unless there is no other.)
    let runs = |i: &&usize| g.dead.get(u.edges[**i].2) != Some(&true);
    let every = !(0..group.len()).filter(|&n| group[n] == dot).any(|n| u.into[n].iter().chain(&u.out[n]).any(|i| runs(&i)));
    let out = |n: usize| u.out[n].iter().filter(move |i| every || runs(i)).map(|&i| (&u.edges[i], &states[i]));
    let into = |n: usize| u.into[n].iter().filter(move |i| every || runs(i)).map(|&i| (&u.edges[i], &states[i]));
    let here = |n: usize| -> Falls {
        if n == 0 { return Falls::Never; }
        let (orig, jump) = u.nodes[n];
        let all: Vec<&Mark> = c.marks.iter().filter(|m| m.node == orig && (m.what.starts_with("drop") || m.what.starts_with("old") || m.what == "scope")).collect();
        let row = jump.map(|j| g.nodes[j].row);
        let own: Vec<&&Mark> = if all.iter().any(|m| m.exit == row) { all.iter().filter(|m| m.exit == row).collect() } else { all.iter().collect() };
        if into(n).all(|(_, s)| s == NOTHING) && into(n).next().is_some() { return Falls::Never; }
        own.iter().map(|m| match m.what.as_str() { "drop" | "old" => Falls::Always, "drop-if" | "old-if" => Falls::Sometimes, _ => Falls::Never }).max().unwrap_or_default()
    };
    // (What only a guard can read isn't here yet.)
    let has = |s: &str| value(s) && !seen(s).starts_with("read");
    // From the group's first nodes on: (node, dropped so far, whether it ever held a value).
    let mut work: Vec<(usize, Falls, bool)> = (0..group.len()).filter(|&n| group[n] == dot && !into(n).any(|(x, _)| group[x.0] == dot))
        .map(|n| (n, Falls::Never, into(n).any(|(_, s)| has(s)))).collect();
    work.extend((0..group.len()).filter(|&n| group[n] == dot && into(n).any(|(x, _)| group[x.0] == dot) && into(n).any(|(x, _)| group[x.0] != dot))
        .map(|n| (n, Falls::Never, into(n).any(|(x, s)| group[x.0] != dot && has(s)))));
    let mut been: BTreeSet<(usize, Falls, bool)> = BTreeSet::new();
    let (mut on, mut end): (BTreeSet<Falls>, BTreeSet<Falls>) = Default::default();
    while let Some((n, so_far, held)) = work.pop() {
        if !been.insert((n, so_far, held)) { continue; }
        let now = so_far.max(here(n));
        let mut any = false;
        for (x, s) in out(n) {
            any = true;
            let held = held || has(s);
            if group[x.1] == dot { work.push((x.1, now, held)); continue; }
            if value(s) { on.insert(now); } else if held || now > Falls::Never { end.insert(now); }
        }
        if !any && (held || now > Falls::Never) && !g.fails.contains(&u.nodes[n].0) { end.insert(now); }
    }
    let all = |w: &BTreeSet<Falls>| match (w.first(), w.last()) {
        (_, None | Some(Falls::Never)) => Falls::Never,
        (Some(Falls::Always), _) => Falls::Always,
        _ => Falls::Sometimes,
    };
    if ticks { (all(&on), all(&end)) } else { (all(&(&on | &end)), Falls::Never) }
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
    let u = u.joined();
    let row = rows(g, &u);
    let group = contract(&u, &row);
    g.columns.iter().map(|c| {
        let mut c = c.clone();
        c.states.push(c.enters.clone());
        column(g, &u, &group, &row, &c)
    }).collect()
}

/// Whether a path only waits between two rows it runs code on, one after the
/// other: what runs in between is another path's.
pub(crate) fn waits(d: &Drawn, from: usize, above: usize, below: usize) -> bool {
    d.code.range(above + 1..below.max(above + 1)).any(|r| !d.before.get(&from).is_some_and(|b| b.contains(r)))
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
        for x in &d.dots { let _ = writeln!(out, "  dot L{} lane {} {:?}{}{}{}", x.row, x.lane, x.what, if x.spur { " spur" } else { "" },
            match x.falls { Falls::Always => " dropped", Falls::Sometimes => " dropped on some ways", Falls::Never => "" },
            match x.tick_falls { Falls::Always => " dropped at the tick", Falls::Sometimes => " dropped at the tick on some ways", Falls::Never => "" }); }
    }
    out
}

impl Graph {
    pub(crate) fn to_text(&self) -> String {
        let mut out = format!("B\t{}\t{}\t{}\n", self.start, self.name, self.body);
        for (r, n, s) in &self.source { let _ = writeln!(out, "S\t{r}\t{n}\t{}", s.trim_end_matches('\n')); }
        for n in &self.nodes { let _ = writeln!(out, "N\t{}\t{}\t{:?}\t{}", n.row, n.loop_end, n.kind, n.label); }
        for ((a, b, back), dead) in self.edges.iter().zip(&self.dead) { let _ = writeln!(out, "E\t{a}\t{b}\t{}\t{}", u8::from(*back), u8::from(*dead)); }
        for j in &self.jumps { let _ = writeln!(out, "J\t{j}"); }
        for n in &self.fails { let _ = writeln!(out, "F\t{n}"); }
        for (n, j) in &self.tails { let _ = writeln!(out, "T\t{n}\t{j}"); }
        for c in &self.columns {
            let _ = writeln!(out, "C\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}", c.name, u8::from(c.needs_drop), u8::from(c.writable), c.enters, c.states.join(" "), c.hash, c.reference, c.places, u8::from(c.given));
            for m in &c.marks { let _ = writeln!(out, "M\t{}\t{}\t{}", m.node, m.what, m.exit.map_or(String::new(), |r| r.to_string())); }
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
                "B" => { g.start = n(1)?; g.name = f[2].to_owned(); g.body = n(3)?; }
                "S" => g.source.push((n(1)?, n(2)?, f[3..].join("\t"))),
                "N" => g.nodes.push(Node { row: n(1)?, loop_end: n(2)?, label: f[4].to_owned(),
                    kind: match f[3] { "Code" => Kind::Code, "ScopeEnd" => Kind::ScopeEnd, "Meet" => Kind::Meet, _ => Kind::Silent } }),
                "E" => { g.edges.push((n(1)?, n(2)?, f[3] == "1")); g.dead.push(f[4] == "1"); }
                "T" => g.tails.push((n(1)?, n(2)?)),
                "J" => g.jumps.push(n(1)?),
                "F" => g.fails.push(n(1)?),
                "C" => g.columns.push(Column { name: f[1].to_owned(), hash: n(6)? as u64, reference: f[7].to_owned(), places: f[8].to_owned(), given: f[9] == "1", needs_drop: f[2] == "1", writable: f[3] == "1", enters: f[4].to_owned(),
                    states: f[5].split(' ').map(str::to_owned).collect(), marks: Vec::new() }),
                "M" => g.columns.last_mut()?.marks.push(Mark { node: n(1)?, what: f[2].to_owned(), exit: n(3) }),
                _ => return None,
            }
        }
        Some(g)
    }
}
#[allow(dead_code)] // (For the command-line driver.)
pub(crate) fn debug_rows(g: &Graph) {
    let u = unroll(g);
    for (i, (n, r)) in u.nodes.iter().zip(rows(g, &u)).enumerate() {
        println!("{i}\t{}\t{:?}\trow {r}\town {}\t{:?}\t-> {:?}", g.nodes[n.0].label, u.kinds[i].1, u.kinds[i].0, n.1, u.edges.iter().filter(|e| e.0 == i).map(|e| e.1).collect::<Vec<_>>());
    }
}
