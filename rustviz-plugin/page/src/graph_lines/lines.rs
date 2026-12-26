//! The rules: from a body's graph to the lines of each column. Nothing here
//! knows rustc, and no rule asks which Rust construct is written somewhere.
use super::rows::{order, rows, unroll, Kind, Unrolled};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write;
use std::rc::Rc;

/// What a place shows on an edge, by its name in `STATES`. (A function has
/// one for each column on each edge.)
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, serde::Serialize)]
pub struct State(u8);
const STATES: [&str; 30] = [NOTHING, "soon", "read+shared", "barred", "counted", "own", "own+shared", "own+mut", "partly", "partly+shared", "partly+mut", "maybe", "maybe+shared", "maybe+mut",
    "moved", "!-", "!soon", "!read+shared", "!barred", "!counted", "!own", "!own+shared", "!own+mut", "!partly", "!partly+shared", "!partly+mut", "!maybe", "!maybe+shared", "!maybe+mut", "!moved"];
impl State {
    pub const NOTHING: State = State(0);
    pub fn of(name: &str) -> State { State(STATES.iter().position(|s| *s == name).unwrap_or_else(|| panic!("no state of a line: {name}")) as u8) }
    /// The same in code that never runs.
    fn unrun(self) -> State { if (self.0 as usize) < STATES.len() / 2 { State(self.0 + STATES.len() as u8 / 2) } else { self } }
    fn bit(self) -> u32 { 1 << self.0 }
}
impl std::ops::Deref for State { type Target = str; fn deref(&self) -> &str { STATES[self.0 as usize] } }
impl std::fmt::Display for State { fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result { f.write_str(self) } }
impl std::fmt::Debug for State { fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result { std::fmt::Debug::fmt(&**self, f) } }
impl PartialEq<str> for State { fn eq(&self, s: &str) -> bool { **self == *s } }
impl PartialEq<&str> for State { fn eq(&self, s: &&str) -> bool { **self == **s } }

#[derive(Clone, Debug)]
pub struct Node { pub row: usize, pub loop_end: usize, pub kind: Kind, pub label: String }
#[derive(Clone, Debug)]
pub struct Mark { pub node: usize, pub what: String,
    /// It is only the answer for this jump, where several share the
    /// instruction.
    pub exit: Occurs }
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub enum Occurs { Every, Only(Option<usize>) }
impl Occurs {
    pub fn on(self,jump:Option<usize>) -> bool {self==Self::Every || self==Self::Only(jump)}
    fn encode(self) -> String {
        match self {
            Self::Every=>String::new(), Self::Only(None)=>"normal".into(),
            Self::Only(Some(exit))=>exit.to_string(),
        }
    }
}
#[derive(Clone, Debug)]
pub struct Column {
    pub name: String,
    /// Which column of today's drawing it is, and its places.
    pub hash: u64,
    pub places: String,
    /// `own`, `ref` (`&`) or `mut` (`&mut`).
    pub reference: String,
    pub needs_drop: bool,
    pub writable: bool,
    /// The state the function starts with.
    pub enters: State,
    /// It is there from the start: a parameter, a `static`.
    pub given: bool,
    /// Earliest row at which the binding exists in the source.
    pub visible_from: usize,
    /// Per edge of the graph.
    pub states: Vec<State>,
    /// The last use of this reference has passed. Replacing the
    /// binding later does not extend this value's line.
    pub idle: BTreeSet<usize>,
    /// A holder cannot be read again until it gets another value.
    /// No lane bridges this cut, even when its binding continues.
    pub stopped: BTreeSet<usize>,
    pub marks: Vec<Mark>,
}
#[derive(Clone, Debug, Default)]
pub struct Graph {
    pub name: String,
    /// The function's own number.
    pub body: usize,
    /// Row, the number the page prints on it, text.
    pub source: Vec<(usize, usize, String)>,
    pub nodes: Vec<Node>,
    /// From, to, and whether it goes back to a loop's start.
    pub edges: Vec<(usize, usize, bool)>,
    /// A mark on the way into a node belongs to that one edge. The
    /// target may also be reached over other edges. Each such mark
    /// gets a point on the edge before equal rows are contracted.
    pub cuts: BTreeMap<usize,usize>,
    /// Edge to another evaluation, mapped to the first point of the old one.
    pub retries: BTreeMap<usize,usize>,
    /// The corresponding instruction in the first copy of this source.
    pub repeated: BTreeMap<usize,usize>,
    /// Instructions belonging to the same loop condition.
    pub tests: BTreeMap<usize,usize>,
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
#[derive(Clone, Debug, PartialEq, serde::Serialize)]
pub struct Piece {
    pub from: usize,
    pub to: usize,
    pub state: State,
    /// The rows its paths run code on, ends included.
    pub rows: BTreeSet<usize>,
    /// The edges of MIR it stands for.
    pub edges: BTreeSet<usize>,
    /// Last separate inputs to a common tail that is still drawn
    /// once per exit. Its later edges have the same MIR identity.
    pub approaches: BTreeSet<usize>,
    /// The row nodes it passes at which something happens to the variable.
    pub passes: BTreeSet<usize>,
    pub lane: usize,
}
#[derive(Clone, Debug, serde::Serialize)]
pub struct Dot { pub node: usize, pub row: usize, pub what: BTreeSet<String>, pub lane: usize, pub spur: bool,
    /// Whether the value is dropped here, on the ways that go on or end at
    /// the dot itself, and on those that end at its tick.
    pub falls: Falls, pub tick_falls: Falls,
    /// The nodes of the graph it stands for: what runs on its row, one after
    /// the other.
    pub nodes: BTreeSet<usize>,
    /// Which of its column's marks it stands for.
    /// A tail can run once for each jump that reaches it. Keep the
    /// jump with that occurrence, including on a shared row.
    pub marks: BTreeSet<(usize,Option<usize>)>,
    /// Only code that never runs stands here.
    pub unrun: bool }
/// On which of the ways through a dot something is dropped.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, serde::Serialize)]
pub enum Falls { #[default] Never, Sometimes, Always }

/// The path either carries one state at the point between these
/// source rows, or it waits for code on a different path.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize)]
pub enum Ink { Here(State), Wait }

#[derive(Clone, Debug, Default, serde::Serialize)]
pub struct Drawn {
    pub name: String,
    pub hash: u64,
    pub reference: String,
    pub writable: bool,
    pub pieces: Vec<Piece>,
    pub ink: Vec<Vec<Ink>>,
    pub dots: Vec<Dot>,
    pub lanes: usize,
    /// Logical side of each stroke when its physical slot is shared
    /// across columns. Caption boundaries follow the logical path.
    #[serde(skip)]
    pub(crate) side: Vec<bool>,
    /// Legs ending on a particular action just before a common tail.
    #[serde(skip)]
    pub(crate) landings:BTreeMap<usize,usize>,
    /// Lane where all pieces at a node meet, with or without an event.
    pub meets:BTreeMap<usize,usize>,
    /// Legs that start at separate dots on the very row where
    /// the lanes meet. Each is part of the first joined stretch.
    pub inlets:BTreeMap<usize,BTreeSet<usize>>,
    /// The paths that contracted into each row with an event.
    pub visits:BTreeMap<usize,Vec<Visit>>,
    /// The rows on which some path runs code.
    pub code: Rc<BTreeSet<usize>>,
    /// Per node a line starts at, the rows all of whose code ran before it.
    pub before: BTreeMap<usize, Rc<BTreeSet<usize>>>,
    /// Row of each row node.
    pub rows: BTreeMap<usize, usize>,
    /// Original order within one pass, before contracting equal rows.
    #[serde(skip)]
    pub(crate) paths: Rc<Paths>,
    /// The rows each edge of the graph leaves from as drawn. (Several: a
    /// loop's start is drawn at its end too.)
    pub leaves: Leaves,
    /// Edges between two rows with a value on them, and those of them that
    /// no piece in their state stands for.
    pub valued: usize,
    pub unlined: Vec<String>,
}

/// Occurrences before contracting rows. A way into a join has a
/// position of its own. The last test of a loop can lead out of the
/// loop, but cannot run the body again within one drawn pass.
#[derive(Clone, Debug, Default, serde::Serialize)]
pub(crate) struct Paths {
    points: Vec<usize>,
    edges: Vec<(usize,usize,usize)>,
    #[serde(skip)]
    next: Vec<Vec<usize>>,
    #[serde(skip)]
    before: Vec<Vec<usize>>,
    #[serde(skip)]
    along: Vec<Vec<usize>>,
}

impl Paths {
    fn new(g: &Graph, u: &Unrolled) -> Self {
        let points = u.nodes.iter().map(|&(n,_)| n).collect::<Vec<_>>();
        let mut before = vec![Vec::new(); g.nodes.len()];
        let mut along = vec![Vec::new(); g.edges.len()+1];
        let mut next = vec![Vec::new(); points.len()+u.edges.len()];
        for (i,&n) in points.iter().enumerate() {before[n].push(i);}
        for (i, &(a,b,e)) in u.edges.iter().enumerate() {
            if g.dead.get(e)==Some(&true) {continue;}
            let edge = points.len()+i;
            next[a].push(edge);
            next[edge].push(b);
            along[e].push(edge);
        }
        Self {points, edges:u.edges.clone(), next, before, along}
    }

    pub(crate) fn before(&self, n:usize) -> &[usize] { &self.before[n] }
    pub(crate) fn along(&self, e:usize) -> &[usize] { &self.along[e] }

    /// An entrance is a position on the incoming edges of this piece,
    /// before the common successor.
    pub(crate) fn entering(&self, p:&Piece, n:usize, sites:&mut Vec<usize>) {
        for &e in &p.edges {
            sites.extend(self.along(e).iter().copied().filter(|&i| {
                let (_,to,_) = self.edges[i-self.points.len()];
                self.points[to]==n
            }));
        }
    }

    /// Which of the next stretch's sites can continue the path so far?
    pub(crate) fn continuing(&self, mut live: Vec<usize>, sites: &[usize]) -> Vec<usize> {
        let mut seen = vec![false; self.next.len()];
        while let Some(n) = live.pop() {
            if !std::mem::replace(&mut seen[n], true) {live.extend(&self.next[n]);}
        }
        sites.iter().copied().filter(|&n| seen[n]).collect()
    }
}

#[test]
fn one_pass_can_follow_a_whole_sequence_of_readings() {
    let mut graph = Graph::default();
    graph.nodes = vec![Node { row: 1, loop_end: 0, kind: Kind::Code, label: String::new() }; 5];
    graph.edges = vec![(0,1,false),(0,2,false),(1,3,false),(2,4,false),(3,4,false),(4,0,true)];
    let p = Paths::new(&graph,&super::rows::unroll(&graph));
    let sites = [p.before(2),p.before(3)].concat();
    let at = p.continuing(p.before(1).to_vec(), &sites);
    assert_eq!(at, [p.before(3)[0]]);
    // Either predecessor can advance to the join, but only one was
    // still possible after starting in arm 1.
    assert!(p.continuing(at.clone(), p.along(3)).is_empty());
    assert_eq!(p.continuing(at, p.along(4)), p.along(4));
    assert_eq!(p.continuing(p.along(4).to_vec(), p.before(4)), [p.before(4)[0]]);
    assert!(p.continuing(p.before(4).to_vec(), p.before(1)).is_empty());
}

#[test]
fn after_retesting_a_loop_the_same_strand_can_leave() {
    let mut graph = Graph::default();
    graph.nodes = (0..5).map(|i|Node {
        row:i+1, loop_end:if i==1 {4} else {0}, kind:Kind::Code, label:String::new(),
    }).collect();
    graph.edges = vec![(0,1,false),(1,2,false),(2,3,false),(3,1,true),(1,4,false)];
    let p = Paths::new(&graph,&super::rows::unroll(&graph));
    let last = p.continuing(p.before(3).to_vec(),p.before(1));
    assert_eq!(last.len(),1);
    assert!(p.continuing(last.clone(),p.before(2)).is_empty());
    assert_eq!(p.continuing(last,p.before(4)),p.before(4));
}

/// Where each edge starts: its nodes in every column's own groups. A line's
/// beginning can stand above the row its node has for the others.
#[derive(Clone, Debug, Default, serde::Serialize)]
pub struct Leaves { of: Rc<Vec<Vec<(usize, usize, usize)>>>, begins: BTreeMap<usize, usize> }
impl Leaves {
    /// The place of the next row in this piece. Retain both row
    /// coordinates through contraction, including copies of loop tests.
    /// An edge spanning another way's rows yields to the edge entering
    /// the code beside this stretch.
    pub fn entering(&self,p:&Piece,above:usize,below:usize) -> usize {
        p.edges.iter().flat_map(|&e| self.of[e].iter().map(move |&(g,start,end)| {
            let start=self.begins.get(&g).copied().unwrap_or(start);
            (end.abs_diff(below),start.abs_diff(above),e)
        })).min().expect("a piece has an input edge").2
    }
    /// The rows an edge leaves from, from above.
    pub fn get(&self, edge: usize) -> Vec<usize> {
        let mut rows: Vec<usize> = self.of.get(edge).into_iter().flatten().map(|(group, row, _)| self.begins.get(group).copied().unwrap_or(*row)).collect();
        rows.sort_unstable();
        rows.dedup();
        rows
    }
}

pub const NOTHING: &str = "-";
/// Marks a state in code that never runs.
pub const UNRUN: char = '!';

/// The state itself, whether its code runs or not.
pub fn seen(state: &str) -> &str { state.trim_start_matches(UNRUN) }
fn value(state: &str) -> bool { seen(state) != NOTHING }

// ------------------------------------------------------------- one column

/// R4: what runs on one row, one after the other, is one node.
fn contract(g:&Graph, u: &Unrolled, row: &[usize]) -> Vec<usize> {
    let mut group: Vec<usize> = (0..u.nodes.len()).collect();
    fn root(group: &mut [usize], n: usize) -> usize {
        let mut n = n;
        while group[n] != n { group[n] = group[group[n]]; n = group[n]; }
        n
    }
    for &(a, b, _) in &u.edges {
        if row[a] == row[b] { let (a, b) = (root(&mut group, a), root(&mut group, b)); group[a.max(b)] = a.min(b); }
    }
    // Keep each operation on its row, even when two evaluations
    // arrive at that row by distinct paths. Never merge across rows.
    if !g.repeated.is_empty() {
        let mut first = BTreeMap::new();
        for (n,&(original,jump)) in u.nodes.iter().enumerate() {
            let Some(&key)=g.repeated.get(&original) else {continue};
            if jump.is_some() || u.copies.contains(&n) {continue;}
            let r=*first.entry((key,row[n])).or_insert(n);
            let (a,b)=(root(&mut group,n),root(&mut group,r));
            group[a.max(b)]=a.min(b);
        }
    }
    (0..u.nodes.len()).map(|n| root(&mut group, n)).collect()
}

fn reach(pieces: &[Piece], out: &Out, from: usize, by: &dyn Fn(&Piece) -> bool) -> BTreeSet<usize> {
    let mut seen = BTreeSet::from([from]);
    let mut work = vec![from];
    while let Some(n) = work.pop() {
        for p in out.from(n).iter().map(|&i| &pieces[i]).filter(|p| by(p)) { if seen.insert(p.to) { work.push(p.to); } }
    }
    seen
}

impl Piece {
    /// In the place of one that is gone.
    const NONE: Piece = Piece { from: 0, to: 0, state: State::NOTHING, rows: BTreeSet::new(), edges: BTreeSet::new(), approaches:BTreeSet::new(), passes: BTreeSet::new(), lane: 0 };
}

/// The pieces that leave each node, in their order.
struct Out(BTreeMap<usize, Vec<usize>>);
impl Out {
    fn of(pieces: &[Piece]) -> Out {
        let mut out: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
        for (i, p) in pieces.iter().enumerate() { out.entry(p.from).or_default().push(i); }
        Out(out)
    }
    fn from(&self, n: usize) -> &[usize] { self.0.get(&n).map_or(&[], |l| l) }
}

/// Another way from a piece's start to its end, all in its state. (A path
/// that runs can stand for one that never does, not the other way round.)
fn other_way(pieces: &[Piece], out: &Out, row: &dyn Fn(usize) -> usize, i: usize) -> Option<Vec<usize>> {
    let p = &pieces[i];
    // (Nothing else leaves its start.)
    if out.from(p.from).len() < 2 { return None; }
    // (Every piece goes down: nothing below its end leads there.)
    let end = row(p.to);
    let mut by: BTreeMap<usize, usize> = BTreeMap::new();
    let mut work = vec![p.from];
    while let Some(n) = work.pop() {
        for &j in out.from(n) {
            let q = &pieces[j];
            if j == i || q.to != p.to && row(q.to) >= end || q.state != p.state && q.state != *seen(&p.state) || by.contains_key(&q.to) { continue; }
            by.insert(q.to, j);
            work.push(q.to);
        }
    }
    let mut way = Vec::new();
    let mut n = p.to;
    while n != p.from { let &j = by.get(&n)?; way.push(j); n = pieces[j].from; }
    Some(way)
}

/// The pieces that lead on from a way before its end, but for its own.
fn leaving(pieces: &[Piece], out: &Out, row: &dyn Fn(usize) -> usize, way: &[usize], end: usize) -> Vec<usize> {
    let mut seen: BTreeSet<usize> = way.iter().copied().collect();
    let mut work: Vec<usize> = way.iter().map(|&j| pieces[j].to).filter(|&n| n != end).collect();
    let mut all = Vec::new();
    while let Some(n) = work.pop() {
        for &j in out.from(n) {
            if !seen.insert(j) { continue; }
            all.push(j);
            if pieces[j].to != end && row(pieces[j].to) < row(end) { work.push(pieces[j].to); }
        }
    }
    all
}

/// What happens to the variable, and which two of these nodes exclude each
/// other: no line leads over both, since it would read "first this, then that".
struct Events<'a> { event: &'a dyn Fn(usize) -> bool, exclude: &'a dyn Fn(usize, usize) -> bool }

impl Events<'_> {
    /// The events on some pieces, but for those at the ends of the whole.
    fn on(&self, pieces: &[Piece], of: &[usize], but: &[usize]) -> BTreeSet<usize> {
        of.iter().flat_map(|&i| pieces[i].passes.iter().copied().chain([pieces[i].from, pieces[i].to])).filter(|n| !but.contains(n) && (self.event)(*n)).collect()
    }

    /// Whether something on the row they part from excludes one of these.
    fn after(&self, fork: usize, all: &BTreeSet<usize>) -> bool { (self.event)(fork) && all.iter().any(|&n| (self.exclude)(fork, n)) }

    fn apart(&self, a: &BTreeSet<usize>, b: &BTreeSet<usize>) -> bool { a.iter().any(|&x| b.iter().any(|&y| (self.exclude)(x, y))) }
}

/// R5: two paths share a line while they agree and nothing happens on two
/// of them that exclude each other. Repeats until nothing changes: a node with one way in and one
/// way out in the same state is no fork; a piece is no line of its own where
/// another way in the same state leads from its start to its end.
fn share(pieces: &mut Vec<Piece>, start: usize, row: &dyn Fn(usize) -> usize, events: &Events<'_>) {
    // (Longest first: the way over the rows stays.)
    let sort = |pieces: &mut Vec<Piece>| pieces.sort_by_cached_key(|p| (std::cmp::Reverse(row(p.to) - row(p.from)), p.rows.len(), p.from, p.to));
    loop {
        sort(pieces);
        let mut out = Out::of(pieces);
        let mut gone = vec![false; pieces.len()];
        // (One that has no other way gets none when another piece goes. One that
        // is held apart from its other way may find a third: then from the start.)
        let mut held = false;
        for i in 0..pieces.len() {
            let Some(way) = other_way(pieces, &out, row, i) else { continue };
            let ends = [pieces[i].from, pieces[i].to];
            let (own, others) = (events.on(pieces, &[i], &ends), events.on(pieces, &way, &ends));
            if events.apart(&own, &others) || events.after(ends[0], &own) || events.after(ends[0], &others) { held = true; continue; }
            // (A third way can leave the other one further down: what happens on
            // it would stand below what happens on this one.)
            if !own.is_empty() && events.apart(&own, &events.on(pieces, &leaving(pieces, &out, row, &way, ends[1]), &ends)) { held = true; continue; }
            // What it stood for, the other way stands for from now on.
            let old = std::mem::replace(&mut pieces[i], Piece::NONE);
            if let Some(l) = out.0.get_mut(&old.from) { l.retain(|&j| j != i); }
            gone[i] = true;
            // (What happens on it, the first of them passes that has its row.)
            if let Some(&j) = way.iter().find(|&&j| old.passes.iter().all(|&n| row(pieces[j].from) <= row(n) && row(n) <= row(pieces[j].to))).or(way.first()) { pieces[j].passes.extend(&old.passes); }
            let mut moved = false;
            for j in way {
                let (a, b, rows) = (row(pieces[j].from), row(pieces[j].to), pieces[j].rows.len());
                pieces[j].edges.extend(&old.edges);
                pieces[j].approaches.extend(&old.approaches);
                pieces[j].rows.extend(old.rows.iter().filter(|r| a <= **r && **r <= b));
                moved |= pieces[j].rows.len() != rows;
            }
            // (More rows: it has another place in the order now.)
            if moved || held { break; }
        }
        if gone.contains(&true) {
            let mut i = 0;
            pieces.retain(|_| { i += 1; !gone[i - 1] });
            continue;
        }
        if join(pieces, start, &sort, events, held) { continue; }
        if whole_region(pieces, events) { continue; }
        break;
    }
}

/// The nodes that are no fork, one after the other from the first: the piece
/// behind goes into the one before. Until two pieces lead from one node to
/// another: they could be one. (`one`: only the first.) Whether there was any.
fn join(pieces: &mut Vec<Piece>, start: usize, sort: &dyn Fn(&mut Vec<Piece>), events: &Events<'_>, one: bool) -> bool {
    let mut into: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    let mut out = Out::of(pieces).0;
    for (i, p) in pieces.iter().enumerate() { into.entry(p.to).or_default().push(i); }
    // (By their places in `pieces`: those that go are taken out at the end.)
    let mut gone = vec![false; pieces.len()];
    let mut any = false;
    let nodes: Vec<usize> = into.keys().copied().filter(|&n| n != start).collect();
    for n in nodes {
        let (&[a], Some(&[b])) = (&into[&n][..], out.get(&n).map(|o| &o[..])) else { continue };
        if pieces[a].state != pieces[b].state || a == b { continue; }
        let (from, to) = (pieces[a].from, pieces[b].to);
        let beside = out[&from].len() > 1 && into[&to].len() > 1;
        // (Of two that are alike the order of before counts: `share` had
        // them sorted before each step.)
        if beside && any { break; }
        let after = std::mem::replace(&mut pieces[b], Piece::NONE);
        pieces[a].to = after.to;
        pieces[a].rows.extend(after.rows);
        pieces[a].edges.extend(after.edges);
        pieces[a].approaches.extend(after.approaches);
        pieces[a].passes.extend(after.passes);
        if (events.event)(n) { pieces[a].passes.insert(n); }
        gone[b] = true;
        any = true;
        for i in into.get_mut(&to).into_iter().flatten() { if *i == b { *i = a; } }
        into.remove(&n);
        out.remove(&n);
        if beside || one { break; }
    }
    if any { let mut i = 0; pieces.retain(|_| { i += 1; !gone[i - 1] }); sort(pieces); }
    any
}

/// R5, for paths that cross each other: between a fork and the first node
/// all its paths lead to, one line if every piece is in the same state (and
/// no two events exclude each other).
fn whole_region(pieces: &mut Vec<Piece>, events: &Events<'_>) -> bool {
    let out = Out::of(pieces);
    for fork in out.0.iter().filter(|(_, o)| o.len() > 1).map(|(n, _)| *n).collect::<Vec<_>>() {
        let all = reach(pieces, &out, fork, &|_| true);
        let meet = all.iter().copied().filter(|&n| n != fork).filter(|&n| {
            let around = reach(pieces, &out, fork, &|p| p.to != n);
            around.iter().all(|&m| !out.from(m).is_empty())
        }).min_by_key(|&n| (reach(pieces, &out, fork, &|p| p.from != n).len(), n));
        let Some(meet) = meet else { continue };
        let inside: Vec<usize> = (0..pieces.len()).filter(|&i| {
            let p = &pieces[i];
            all.contains(&p.from) && p.from != meet && reach(pieces, &out, p.to, &|_| true).contains(&meet)
        }).collect();
        if inside.len() < 2 || inside.iter().any(|&i| pieces[i].state != pieces[inside[0]].state) { continue; }
        // (Not if another path comes in from outside.)
        let within: BTreeSet<usize> = inside.iter().map(|&i| pieces[i].from).collect();
        if pieces.iter().enumerate().any(|(i, p)| !inside.contains(&i) && p.to != fork && within.contains(&p.to)) { continue; }
        let inner = events.on(pieces, &inside, &[fork, meet]);
        // (What happens on the row they part from can already be on one of
        // them: `x if x > 0 => show(&s),` and the arm below it.)
        if events.apart(&inner, &inner) || events.after(fork, &inner) { continue; }
        let mut one = pieces[inside[0]].clone();
        (one.from, one.to) = (fork, meet);
        one.passes.extend(&inner);
        for &i in &inside { one.passes.extend(&pieces[i].passes); one.rows.extend(&pieces[i].rows); one.edges.extend(&pieces[i].edges); one.approaches.extend(&pieces[i].approaches); }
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
        let out = Out::of(pieces);
        let ends: BTreeSet<usize> = pieces.iter().map(|p| p.to).filter(|&n| out.from(n).is_empty()).collect();
        let Some(&last) = ends.iter().max_by_key(|&&n| (row(n), n)) else { return };
        // (All ways lead there: none ends by itself.)
        if ends.len() == 1 { return; }
        let on: BTreeSet<usize> = pieces.iter().map(|p| p.from).filter(|&n| reach(pieces, &out, n, &|_| true).contains(&last)).chain([last]).collect();
        let quiet = pieces.iter().position(|p| {
            if on.contains(&p.to) || !on.contains(&p.from) { return false; }
            let beyond = reach(pieces, &out, p.to, &|_| true);
            // (The line it shares has to go on in its state for as long.)
            let until = beyond.iter().map(|&n| row(n)).max().unwrap_or(0);
            let beside = reach(pieces, &out, p.from, &|q| q.state == p.state && on.contains(&q.to));
            beside.iter().any(|&n| row(n) >= until) && pieces.iter().filter(|q| beyond.contains(&q.from)).all(|q| q.state == p.state) && !beyond.iter().chain(&p.passes).any(|&n| goes(n)) && !pieces.iter().filter(|q| beyond.contains(&q.from)).flat_map(|q| &q.passes).any(|&n| goes(n)) && {
                let of = |from: &BTreeSet<usize>, all: bool| (0..pieces.len()).filter(|&j| from.contains(&pieces[j].from) && (all || on.contains(&pieces[j].to))).collect::<Vec<_>>();
                let mut own = events.on(pieces, &of(&beyond, true), &[p.from]);
                own.extend(p.passes.iter().chain([&p.to]).filter(|&&n| (events.event)(n)));
                // (Also of another end: that can come onto the same line.)
                let others: Vec<usize> = of(&reach(pieces, &out, p.from, &|q| q.to != p.to), true).into_iter().filter(|&j| pieces[j].to != p.to && !beyond.contains(&pieces[j].from)).collect();
                !events.apart(&own, &events.on(pieces, &others, &[p.from]))
            }
        });
        let Some(i) = quiet else { return };
        let mut beyond = reach(pieces, &out, pieces[i].to, &|_| true);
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
                p.approaches.extend(&g.approaches);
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
/// new one before its scope ends (`over`: what comes then is another variable
/// of the column).
fn shown(pieces: &[Piece], in_doubt: &dyn Fn(usize) -> bool, over: &dyn Fn(usize) -> bool) -> Vec<bool> {
    let has = |p: &Piece| value(&p.state);
    let leave = Out::of(pieces);
    let mut arrive: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    for (i, p) in pieces.iter().enumerate() { arrive.entry(p.to).or_default().push(i); }
    let from = |n: usize| leave.from(n).iter().map(|&i| &pieces[i]);
    let to = |n: usize| arrive.get(&n).into_iter().flatten().map(|&i| &pieces[i]);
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
            while let Some(n) = work.pop() { if !over(n) && done.insert(n) { if from(n).any(has) { if !to(n).any(has) { return true; } continue; } work.extend(from(n).map(|q| q.to)); } }
            false
        };
        meets && leaves || doubt && had || from(p.from).any(has) && to(p.from).any(has) && anew()
    }).collect()
}

/// R8: lanes. The path that goes on furthest stays in its lane, and paths
/// meet in the lane that was there first. Every other way out gets a lane to
/// the right, the short ones nearest, so that lanes don't cross.
fn place(pieces: &mut [Piece], start: usize, row: &dyn Fn(usize) -> usize, events: &Events<'_>, anchored: &dyn Fn(usize)->bool) -> BTreeMap<usize, usize> {
    struct Way { from: usize, to: usize, first: usize, depth: usize, parent: Option<usize>, lane: usize }
    let mut ways: Vec<Way> = Vec::new();
    let mut way_of: BTreeMap<usize, usize> = BTreeMap::new();
    let mut of_piece: Vec<usize> = vec![0; pieces.len()];
    let nodes: BTreeSet<(usize, usize)> = pieces.iter().flat_map(|p| [p.from, p.to]).chain([start]).map(|n| (row(n), n)).collect();
    let leave = Out::of(pieces);
    let mut arrive: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    for (i, p) in pieces.iter().enumerate() { arrive.entry(p.to).or_default().push(i); }
    for (r, n) in nodes {
        let arrives = arrive.get(&n).into_iter().flatten().map(|&i| of_piece[i]).min_by_key(|&w| (ways[w].depth, w));
        let own = arrives.unwrap_or_else(|| {
            ways.push(Way { from: r, to: r, first: r, depth: 0, parent: None, lane: 0 });
            ways.len() - 1
        });
        way_of.insert(n, own);
        let mut out: Vec<usize> = leave.from(n).to_vec();
        // (Where only one goes on nothing is compared.)
        let ends: BTreeMap<usize, usize> = if out.len() < 2 { BTreeMap::new() } else { out.iter().map(|&i| (i, reach(pieces, &leave, pieces[i].to, &|_| true).into_iter().map(row).max().unwrap_or(0))).collect() };
        let end = |i: usize| ends.get(&i).copied().unwrap_or(0);
        let furthest = ends.values().copied().max().unwrap_or(0);
        let code = |i: usize| pieces[i].rows.iter().copied().find(|&x| x > r).unwrap_or(usize::MAX);
        // (What can't happen after what is here goes aside.)
        let aside = |i: usize| events.after(n, &events.on(pieces, &[i], &[n]));
        // (Where several go on as far, the one whose code comes first; never
        // the one no path runs.)
        out.sort_by_cached_key(|&i| (pieces[i].state.starts_with(UNRUN), end(i) < furthest, aside(i), code(i), pieces[i].rows.len()));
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
    // An unnamed end beside the end of its parent lane closes
    // into it. In particular a whole can have its own drop pin
    // when the corresponding field ends without one. Never bend
    // the lane away from an event of its own.
    way_of.into_iter().map(|(n, mut w)| {
        if leave.from(n).is_empty() && !anchored(n) {
            while let Some(parent)=ways[w].parent {
                if ways[parent].to!=row(n) {break;}
                w=parent;
            }
        }
        (n,ways[w].lane)
    }).collect()
}

/// The column's state on each edge as its own paths have it. MIR joins paths
/// that are drawn apart (the drops several `return`s share), and says there
/// what holds for all of them together: a value that no path here brought
/// isn't here, and one that every path here has isn't in doubt.
fn on_own_paths(g: &Graph, u: &Unrolled, common: &Common, c: &Column) -> (Vec<State>,BTreeMap<usize,BTreeSet<usize>>) {
    let mut paths:BTreeMap<usize,BTreeSet<usize>>=BTreeMap::new();
    let mut states: Vec<State> = u.edges.iter().map(|x| c.states[x.2]).collect();
    let (into, out) = (&u.into, &u.out);
    const NONE: u32 = 1;
    let mut all: Vec<u32> = vec![0; g.nodes.len()];
    for (e, x) in g.edges.iter().enumerate() { all[x.1] |= c.states[e].bit(); }
    all[g.start] |= c.enters.bit();
    let acts: BTreeSet<usize> = c.marks.iter().filter(|m| matches!(m.what.as_str(), "init" | "move" | "part" | "drop" | "drop-if" | "scope")).map(|m| m.node).collect();
    let parts: u32 = (0..STATES.len()).filter(|&i| STATES[i].starts_with("partly")).map(|i| 1 << i).sum();
    for &n in &common.order {
        let (node, here) = (u.nodes[n].0, into[n].iter().fold(0, |all, &i| all | states[i].bit()));
        // (All paths MIR knows come this way: it is right, but for parts. Each
        // of two parts may be gone while no path took both; and where every
        // path took all of its own variant, nothing is left, whatever another
        // variant would have.)
        // (A loop's start also has what a later pass brings.)
        if common.heads.contains(&node) && into[n].iter().any(|&i| !g.edges.get(u.edges[i].2).is_some_and(|x| x.2)) { continue; }
        let apart = here != all[node];
        if here==0 {continue;}
        // Remember the inputs we used before the merge. After that
        // instruction MIR has just one edge. Its copies in the page
        // still have different inputs, even if the kind of brush did
        // not change (a loan held on just one way, for example).
        let separate=common.distributed.contains(&node) && !acts.contains(&node);
        let mut before=BTreeSet::new();
        if separate {
            for &i in &into[n] {
                if let Some(earlier)=paths.get(&i) {before.extend(earlier);}
                else {before.insert(u.edges[i].2);}
            }
        }
        let adjust=apart || here & !parts == 0 || here & !NONE == 0;
        if !adjust && !separate {continue;}
        for &i in &out[n] {
            if adjust {
                let refused = states[i] == "barred" || states[i] == "counted";
                let unsure = states[i].starts_with("maybe") || refused;
                if here == NONE { if unsure || all[node] & states[i].bit() != 0 && all[node] & NONE == 0 { states[i] = State::NOTHING; } }
                else if unsure && !refused && !acts.contains(&node) && here.count_ones() == 1 { states[i] = State(here.trailing_zeros() as u8); }
            }
            // A loan held on just one input can itself change
            // the brush at the merge. This does not change which
            // separate predecessor this copy of the tail took.
            if separate {paths.insert(i,before.clone());}
        }
    }
    (states,paths)
}

/// What is the same for every column of a function.
struct Common {
    /// The nodes, each after all that lead to it.
    order: Vec<usize>,
    /// Where loops start.
    heads: BTreeSet<usize>,
    /// The nodes of each row node, and those that stand for each of the graph's.
    members: BTreeMap<usize, Vec<usize>>,
    copies_of: Vec<Vec<usize>>,
    distributed:BTreeSet<usize>,
    /// The row nodes with code that runs, and the rows with code.
    run: BTreeSet<usize>,
    code: Rc<BTreeSet<usize>>,
    paths: Rc<Paths>,
    leaves: Rc<Vec<Vec<(usize, usize, usize)>>>,
    /// Asked for a line's start: the rows all of whose code ran before.
    before: std::cell::RefCell<BTreeMap<usize, Rc<BTreeSet<usize>>>>,
}
impl Common {
    fn new(g: &Graph, u: &Unrolled, group: &[usize], row: &[usize]) -> Common {
        let pairs: Vec<(usize, usize)> = u.edges.iter().map(|x| (x.0, x.1)).collect();
        let mut members: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
        for (n, at) in group.iter().enumerate() { members.entry(*at).or_default().push(n); }
        let mut copies_of = vec![Vec::new(); g.nodes.len()];
        for (n, x) in u.nodes.iter().enumerate() { copies_of[x.0].push(n); }
        let mut leaves = vec![Vec::new(); g.edges.len() + 1];
        for &(a, b, e) in &u.edges { leaves[e].push((group[a], row[a], row[b])); }
        let distributed=g.tails.iter().map(|&(n,_)|n).filter(|&n|copies_of[n].len()>1).collect();
        Common { paths: Rc::new(Paths::new(g,u)), distributed, order: order(u.nodes.len(), &pairs), heads: g.edges.iter().filter(|x| x.2).map(|x| x.1).collect(), members, copies_of,
            run: u.edges.iter().filter(|x| g.dead.get(x.2) != Some(&true)).flat_map(|x| [group[x.0], group[x.1]]).collect(),
            code: Rc::new(u.kinds.iter().zip(row).filter(|(k, _)| k.1 == Kind::Code).map(|(_, &r)| r).collect()), leaves: Rc::new(leaves), before: Default::default() }
    }
    fn before(&self, u: &Unrolled, row: &[usize], from: usize) -> Rc<BTreeSet<usize>> {
        self.before.borrow_mut().entry(from).or_insert_with(|| {
            let mut seen = vec![false; u.nodes.len()];
            let mut work: Vec<usize> = self.members.get(&from).cloned().unwrap_or_default();
            for &n in &work { seen[n] = true; }
            while let Some(n) = work.pop() { for &e in &u.into[n] { let p = u.edges[e].0; if !std::mem::replace(&mut seen[p], true) { work.push(p); } } }
            let of = |ran: bool| (0..seen.len()).filter(|&n| u.kinds[n].1 == Kind::Code && seen[n] == ran).map(|n| row[n]).collect::<BTreeSet<usize>>();
            let others = of(false);
            Rc::new(of(true).into_iter().filter(|r| !others.contains(r)).collect())
        }).clone()
    }
}

/// R1 holds along a line: where one begins, nothing stands above it, so it
/// begins on the row its value is written on, whatever ran further down.
fn beginnings(u: &Unrolled, group: &[usize], row: &[usize], states: &[State], c: &Column) -> BTreeMap<usize, usize> {
    let stores: BTreeSet<usize> = c.marks.iter().filter(|m| m.what == "init").map(|m| m.node).collect();
    if stores.is_empty() { return BTreeMap::new(); }
    let arrives: BTreeSet<usize> = u.edges.iter().zip(states).filter(|(x, s)| value(s) && group[x.0] != group[x.1]).map(|(x, _)| group[x.1]).collect();
    // A replacement starts a new value only after evaluation of its
    // RHS. Moving it up to the written LHS can cross a gap where the
    // previous value already lost a loan.
    let resumes: BTreeSet<_>=u.edges.iter().filter(|x|c.stopped.contains(&x.2))
        .map(|x|group[x.1]).collect();
    let mut out: BTreeMap<usize, usize> = BTreeMap::new();
    for (n, &(node, jump)) in u.nodes.iter().enumerate().filter(|(_, x)| stores.contains(&x.0)) {
        if resumes.contains(&group[n]) {continue;}
        let (own, kind) = u.kinds[n];
        let own=own.max(c.visible_from);
        if kind == Kind::Code && jump.is_none() && own < row[n] && stores.contains(&node) && !arrives.contains(&group[n]) {
            out.entry(group[n]).and_modify(|r| *r = own.min(*r)).or_insert(own);
        }
    }
    out
}

/// One visit before row contraction. Each input is a predecessor
/// on this row (None on entry), the original edge and whether the
/// binding was present. A value can be unusable while its binding
/// is still in scope. An output leaves the row or the function.
#[derive(Clone,Debug, serde::Serialize)]
pub struct Visit {
    pub point:usize,
    pub jump:Option<usize>,
    pub inputs:Vec<(Option<usize>,usize,bool)>,
    pub exits:Vec<Option<usize>>,
    pub pins:Vec<usize>,
}

fn visits(u:&Unrolled, common:&Common, at:&dyn Fn(usize)->usize,
          present:&dyn Fn(usize)->bool, pins:&BTreeMap<usize,Vec<usize>>)->BTreeMap<usize,Vec<Visit>> {
    let mut rows:BTreeMap<_,Vec<Visit>>=pins.keys().map(|&n|(at(n),vec![])).collect();
    let mut positions=vec![None;u.nodes.len()];
    for &n in &common.order {
        let row=at(n);
        let Some(here)=rows.get_mut(&row) else {continue};
        let (point,jump)=u.nodes[n];
        let inputs=u.into[n].iter().map(|&i| {
            let (from,_,way)=u.edges[i];
            let prev=(at(from)==row).then(||positions[from].unwrap());
            (prev,way,present(i))
        }).collect();
        let mut exits=u.out[n].iter().filter_map(|&i| {
            let (_,to,way)=u.edges[i];
            (at(to)!=row).then_some(Some(way))
        }).collect::<Vec<_>>();
        if u.out[n].is_empty() {exits.push(None);}
        positions[n]=Some(here.len());
        here.push(Visit {point,jump,inputs,exits,pins:pins.get(&n).cloned().unwrap_or_default()});
    }
    rows
}

/// Two ways may both end on the same written row. Where one leaves
/// the scope and another performs a different action, the latter still
/// needs a dot free of the former's drop. Compare the visits before
/// row contraction. A common argument followed by its cleanup needs
/// no separate place.
fn separate_end(
    u: &Unrolled,
    group: &[usize],
    common: &Common,
    c: &Column,
    row: usize,
    pins: &BTreeSet<(usize,Option<usize>)>,
) -> bool {
    let mut leaving = Vec::new();
    let mut acting = Vec::new();
    for &(i, jump) in pins {
        let mark = &c.marks[i];
        let places = match mark.what.as_str() {
            "scope" | "drop" | "drop-if" | "never" if jump.is_some() => &mut leaving,
            "scope" | "drop" | "drop-if" | "never" | "param" => continue,
            _ => &mut acting,
        };
        places.extend(common.copies_of[mark.node].iter().copied()
            .filter(|&m| group[m]==row && !u.copies.contains(&m) && u.nodes[m].1==jump));
    }
    let reaches = |from:usize, to:usize| {
        let mut seen = BTreeSet::from([from]);
        let mut work = vec![from];
        while let Some(n) = work.pop() {
            if n==to {return true;}
            for &e in &u.out[n] {
                let m = u.edges[e].1;
                if !u.copies.contains(&m) && group[m]==row && seen.insert(m) {work.push(m);}
            }
        }
        false
    };
    leaving.iter().any(|&a| acting.iter().any(|&b| !reaches(a,b) && !reaches(b,a)))
}

fn column(g: &Graph, u: &Unrolled, common: &Common, group: &[usize], row: &[usize], c: &Column) -> Drawn {
    let (states,paths) = on_own_paths(g, u, common, c);
    let begins = beginnings(u, group, row, &states, c);
    let at = |n: usize| begins.get(&group[n]).copied().unwrap_or(row[n]);
    let mut pieces: Vec<Piece> = Vec::new();
    let mut known: BTreeMap<(usize, usize, State), usize> = BTreeMap::new();
    for (i,(&(a, b, e), &state)) in u.edges.iter().zip(&states).enumerate() {
        let (from, to) = (group[a], group[b]);
        // (Nothing leads to a beginning.)
        if from == to || begins.contains_key(&to) || c.stopped.contains(&e) || c.idle.contains(&e) { continue; }
        let state = if g.dead.get(e) == Some(&true) { state.unrun() } else { state };
        match known.get(&(from, to, state)) {
            Some(&q) => {
                pieces[q].edges.insert(e);
                if let Some(inputs)=paths.get(&i) {pieces[q].approaches.extend(inputs);}
            }
            None => {
                known.insert((from, to, state), pieces.len());
                pieces.push(Piece { from, to, state, rows: BTreeSet::from([at(a), at(b)]), edges: BTreeSet::from([e]), approaches:paths.get(&i).cloned().unwrap_or_default(), passes: BTreeSet::new(), lane: 0 });
            }
        }
    }
    // Marks by row node; one mark per kind.
    let mut marks: BTreeMap<usize, BTreeSet<String>> = BTreeMap::new();
    let mut spurs: BTreeSet<usize> = BTreeSet::new();
    let mut leaves_by: BTreeSet<usize> = BTreeSet::new();
    // (What a loop's test does is told where it is written, not again at the
    // loop's end.)
    let again = |n: usize| u.copies.contains(&n);
    let mut of = BTreeMap::<_, BTreeSet<_>>::new();
    let mut pins=BTreeMap::<usize,Vec<_>>::new();
    // The instructions of each at which something happens.
    let mut acts: BTreeMap<usize, BTreeSet<usize>> = BTreeMap::new();
    for (i, m) in c.marks.iter().enumerate() {
        // (Not the entry, which only stands for the way in.)
        for &n in common.copies_of[m.node].iter().filter(|&&n| n != 0) {
            if again(n) || !m.exit.on(u.nodes[n].1) { continue; }
            marks.entry(group[n]).or_default().insert(m.what.clone());
            of.entry(group[n]).or_default().insert((i,u.nodes[n].1));
            pins.entry(n).or_default().push(i);
            if m.what!="scope" && (m.what != "never" || c.needs_drop) { acts.entry(group[n]).or_default().insert(n); }
        }
    }
    let start = group[0];
    if value(&c.enters) || c.given { marks.entry(start).or_default().insert("param".to_owned()); }
    // A path on which the value ends at a dot, given away, dropped, or with
    // the path itself (a jump, a call that never returns): the line of the
    // others may go on. (Not if the path has a value again on that row.)
    let ends: BTreeSet<usize> = c.marks.iter().filter(|m| matches!(m.what.as_str(), "never" | "move" | "part" | "drop" | "drop-if")).map(|m| m.node).collect();
    let here = |s: &State| value(s) && *s != "soon";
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
    // (Where a reference's line, or that of what is behind one, just ends is told
    // by its dot like an event. Not a loop's end, where it goes round.)
    let mut quiet: BTreeSet<usize> = BTreeSet::new();
    for (&n, all) in common.members.iter().filter(|(n, _)| !marks.contains_key(n)) {
        let comes: BTreeSet<usize> = all.iter().copied().filter(|&m| u.into[m].iter().any(|&i| here(&states[i]))).collect();
        let stops=all.iter().any(|&m|u.out[m].iter().any(|&i|c.stopped.contains(&u.edges[i].2)));
        if comes.is_empty() || !stops && c.reference == "own" && !c.places.starts_with('*') || all.iter().any(|&m| again(m)) || all.iter().any(|&m| u.out[m].iter().any(|&i| group[u.edges[i].1] != n && states[i] != State::NOTHING)) { continue; }
        quiet.insert(n);
        acts.entry(n).or_default().extend(comes);
    }
    let event = |n: usize| quiet.contains(&n) || marks.get(&n).is_some_and(|m| m.iter().any(|w| match w.as_str() { "param" | "scope" | "end" | "anew" => false, "never" => c.needs_drop, _ => true }));
    // (Around a loop both can come first. Out of it only one can.)
    let none = BTreeSet::new();
    let at_all = |n: usize| acts.get(&n).unwrap_or(&none);
    let forward = |a: usize, b: usize| {
        let (to, mut met) = (at_all(b), at_all(a).clone());
        let mut work: Vec<usize> = met.iter().copied().collect();
        while let Some(n) = work.pop() { if to.contains(&n) { return true; } work.extend(u.out[n].iter().map(|&i| u.edges[i].1).filter(|&m| met.insert(m))); }
        false
    };
    let later = |a: usize, b: usize| {
        let of = |n: usize| at_all(n).iter().map(|&m| u.nodes[m].0).collect::<BTreeSet<_>>();
        let (mut met, to) = (of(a), of(b));
        let mut work: Vec<usize> = met.iter().copied().collect();
        while let Some(n) = work.pop() { if to.contains(&n) { return true; } work.extend(g.edges.iter().enumerate().filter(|(e, x)| x.0 == n && g.dead.get(*e) != Some(&true)).map(|(_, x)| x.1).filter(|&m| met.insert(m))); }
        false
    };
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
    // (An assignment ends what was there before, too, but not the scope.)
    let given = |n: usize| marks.get(&n).is_some_and(|m| m.contains("init"));
    let over: BTreeSet<usize> = c.marks.iter().filter(|m| m.what == "scope").flat_map(|m| &common.copies_of[m.node]).map(|&n| group[n]).filter(|&n| !given(n)).collect();
    let show = shown(&pieces, &|n| marks.get(&n).is_some_and(|m| m.contains("drop-if")), &|n| over.contains(&n));
    let mut kept: Vec<Piece> = pieces.into_iter().zip(show).filter(|(_, s)| *s).map(|(p, _)| p).collect();
    // (A fork of which only one way shows is none.)
    share(&mut kept, usize::MAX, &at, &events);
    let lane = place(&mut kept, start, &at, &events, &|n| of.contains_key(&n) || leaves_by.contains(&n));
    let mut dots: BTreeMap<usize, Dot> = BTreeMap::new();
    // A lane can turn, split or join without an event. Only pins
    // supplied by the ledger have a reason to put a dot on the line.
    for (n,pins) in of {
        let what = marks.remove(&n).unwrap();
        let on_line = lane.get(&n).copied().or_else(|| kept.iter().find(|p| p.passes.contains(&n)).map(|p| p.lane)).or_else(|| kept.iter()
            .filter(|p| at(p.from) < at(n) && at(n) < at(p.to) && p.rows.contains(&at(n))).map(|p| p.lane).min())
            .or_else(|| kept.iter().filter(|p| at(p.from) < at(n) && at(n) < at(p.to)).map(|p| p.lane).min());
        let structure = kept.iter().any(|p| p.from == n || p.to == n);
        let lane = on_line.unwrap_or(0);
        // (Its own lane goes on past the row on which that path ends.)
        // (And no line of its own waits for it: a value that moved away has its
        // arrow. One that a way out ends with has only this.)
        let waits = !leaves_by.contains(&n) && kept.iter().any(|p| p.from == n && !value(&p.state));
        // (What drops nothing on that way out and gives nothing away needs no
        // sign there.)
        // (Unless what happens to it here happens on that way alone: a line
        // that goes on would say it is this way's.)
        let alone = || acts.get(&n).is_some_and(|a| a.iter().any(|&m| {
            let (mut seen, mut work) = (BTreeSet::from([m]), vec![m]);
            while let Some(m) = work.pop() {
                for (x, s) in u.out[m].iter().map(|&i| (&u.edges[i], &states[i])) { if group[x.1] != n && here(s) { return false; } if group[x.1] == n && seen.insert(x.1) { work.push(x.1); } }
            }
            true
        }));
        let gone = ["move", "part"].iter().any(|w| what.contains(*w)) || c.needs_drop && what.contains("never");
        let leaves = gone || what.contains("drop") || what.contains("drop-if") || alone();
        let spur = spurs.contains(&n) && leaves && !waits && kept.iter().any(|p| p.lane == lane && value(&p.state) && at(p.from) <= at(n) && at(n) < at(p.to))
            || separate_end(u, group, common, c, n, &pins);
        if !structure && !spur && what.iter().all(|w| w=="end") { continue; }
        let mut near = kept.iter().filter(|p| p.from == n || p.to == n).peekable();
        let unrun = near.peek().is_some() && near.all(|p| p.state.starts_with(UNRUN)) || !structure && !common.run.contains(&n);
        // Geometry does not decide whether the owner still has a value.
        // The same fact as the hover supplies any notches after grouping.
        let (falls, tick_falls) = (Falls::Never, Falls::Never);
        // (A field's line ends with that of the whole: a dot there says that
        // something of it is dropped.)
        let field = c.places.contains('.');
        if field && !spur && what.contains("scope") && what.iter().all(|w| matches!(w.as_str(), "scope" | "end" | "gives")) && structure && !kept.iter().any(|p| p.from == n) { continue; }
        dots.insert(n, Dot { node: n, row: at(n), what, lane, spur, falls, tick_falls, nodes: common.members.get(&n).into_iter().flatten().map(|&m| u.nodes[m].0).collect(),
            marks: pins, unrun });
    }
    let mut valued = 0;
    let mut unlined = Vec::new();
    for (&(a, b, e), state) in u.edges.iter().zip(&states).filter(|(x, s)| group[x.0] != group[x.1] && **s != State::NOTHING) {
        valued += 1;
        if !kept.iter().any(|p| p.edges.contains(&e) && *seen(&p.state) == **state) { unlined.push(format!("L{}-{} {state}", at(a), at(b))); }
    }
    // (A call over several rows starts above what it is made of.)
    let before = kept.iter().map(|p| p.from).collect::<BTreeSet<_>>().into_iter().map(|from| (from, common.before(u, row, from))).collect();
    let lanes = kept.iter().map(|p| p.lane + 1).max().unwrap_or(1);
    let rows = kept.iter().flat_map(|p| [p.from, p.to]).chain(dots.keys().copied()).map(|n| (n, at(n))).collect();
    let present=|i:usize| value(&states[i]) ||
        c.reference=="own" && c.stopped.contains(&u.edges[i].2);
    let visits=visits(u,common,&at,&present,&pins);
    Drawn { landings:BTreeMap::new(), side: vec![], paths: common.paths.clone(), visits, name: c.name.clone(), hash: c.hash, reference: c.reference.clone(), writable: c.writable, code: common.code.clone(), before, pieces: kept, ink: vec![], dots: dots.into_values().collect(), lanes, meets:lane, inlets:BTreeMap::new(), rows, leaves: Leaves { of: common.leaves.clone(), begins }, valued, unlined }
}

pub fn draw(g: &Graph, results:&[usize]) -> (Vec<Drawn>,BTreeMap<usize,Vec<Visit>>) {
    let (columns, caller, _) = project(g,results,super::rows::pass(g));
    (columns, caller)
}

pub fn project(g:&Graph,results:&[usize],pass:super::rows::Pass) -> (Vec<Drawn>,BTreeMap<usize,Vec<Visit>>,Vec<usize>) {
    let mut u = super::rows::from_pass(g,pass);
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
    let mut row = rows(g, &u);
    u.passes(g, &mut row);
    let u = u.joined();
    let group = contract(g,&u, &row);
    let common = Common::new(g, &u, &group, &row);
    // The caller has no visible column. It can receive a result on
    // any way through a return row.
    let mut returns=BTreeMap::<usize,Vec<usize>>::new();
    for (i,&point) in results.iter().enumerate() {
        for &n in &common.copies_of[point] {
            if !u.copies.contains(&n) {returns.entry(n).or_default().push(i);}
        }
    }
    let caller=if returns.is_empty() {BTreeMap::new()}
        else {visits(&u,&common,&|n|row[n],&|_|true,&returns)};
    let columns=g.columns.iter().map(|c| {
        let mut c = c.clone();
        c.states.push(c.enters);
        // An initializer can have internal branches and statement
        // boundaries. Its result starts at the written receipt. The
        // source columns still show where the operands left them.
        if c.visible_from!=0 && (c.marks.iter().any(|m|m.what=="init" &&
            common.copies_of[m.node].iter().any(|&n|row[n]<c.visible_from))
            || u.edges.iter().any(|&(n,_,e)|row[n]<c.visible_from && value(&c.states[e]))) {
            let bound=row.iter().map(|&r|r.max(c.visible_from)).collect::<Vec<_>>();
            let groups=contract(g,&u,&bound);
            let view=Common::new(g,&u,&groups,&bound);
            column(g,&u,&view,&groups,&bound,&c)
        } else {
            column(g, &u, &common, &group, &row, &c)
        }
    }).collect();
    let mut settled: Vec<usize> = g.nodes.iter().map(|n| n.row).collect();
    for (i, &(node, jump)) in u.nodes.iter().enumerate() {
        if !u.copies.contains(&i) && jump.is_none() {
            settled[node] = row[i];
        }
    }
    (columns,caller,settled)
}

/// Whether a path only waits between two rows it runs code on, one after the
/// other: what runs in between is another path's.
pub fn waits(d: &Drawn, from: usize, above: usize, below: usize) -> bool {
    d.code.range(above + 1..below.max(above + 1)).any(|r| !d.before.get(&from).is_some_and(|b| b.contains(r)))
}

// ---------------------------------------------------------------- as text

pub fn to_text(drawn: &[Drawn]) -> String {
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
    pub fn to_text(&self) -> String {
        let mut out = format!("B\t{}\t{}\t{}\n", self.start, self.name, self.body);
        for (r, n, s) in &self.source { let _ = writeln!(out, "S\t{r}\t{n}\t{}", s.trim_end_matches('\n')); }
        for (n,id) in &self.tests {let _=writeln!(out, "H\t{n}\t{id}");}
        for n in &self.nodes { let _ = writeln!(out, "N\t{}\t{}\t{:?}\t{}", n.row, n.loop_end, n.kind, n.label); }
        for ((a, b, back), dead) in self.edges.iter().zip(&self.dead) { let _ = writeln!(out, "E\t{a}\t{b}\t{}\t{}", u8::from(*back), u8::from(*dead)); }
        for (e,n) in &self.cuts { let _ = writeln!(out, "K\t{e}\t{n}"); }
        for j in &self.jumps { let _ = writeln!(out, "J\t{j}"); }
        for n in &self.fails { let _ = writeln!(out, "F\t{n}"); }
        for (n, j) in &self.tails { let _ = writeln!(out, "T\t{n}\t{j}"); }
        for c in &self.columns {
            let _ = writeln!(out, "C\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}", c.name, u8::from(c.needs_drop), u8::from(c.writable), c.enters, c.states.iter().map(|s| &**s).collect::<Vec<_>>().join(" "), c.hash, c.reference, c.places, u8::from(c.given), c.visible_from);
            for m in &c.marks { let _ = writeln!(out, "M\t{}\t{}\t{}", m.node, m.what, m.exit.encode()); }
        }
        out
    }

    #[allow(dead_code)] // (The command-line driver reads it back.)
    pub fn from_text(text: &str) -> Option<Graph> {
        let mut g = Graph::default();
        for line in text.lines() {
            let f: Vec<&str> = line.split('\t').collect();
            let n = |i: usize| f.get(i).and_then(|x| x.parse::<usize>().ok());
            match f[0] {
                "B" => { g.start = n(1)?; g.name = f[2].to_owned(); g.body = n(3)?; }
                "H" => {g.tests.insert(n(1)?,n(2)?);}
                "K" => {g.cuts.insert(n(1)?,n(2)?);}
                "S" => g.source.push((n(1)?, n(2)?, f[3..].join("\t"))),
                "N" => g.nodes.push(Node { row: n(1)?, loop_end: n(2)?, label: f[4].to_owned(),
                    kind: match f[3] { "Code" => Kind::Code, "ScopeEnd" => Kind::ScopeEnd, "Meet" => Kind::Meet, _ => Kind::Silent } }),
                "E" => { g.edges.push((n(1)?, n(2)?, f[3] == "1")); g.dead.push(f[4] == "1"); }
                "T" => g.tails.push((n(1)?, n(2)?)),
                "J" => g.jumps.push(n(1)?),
                "F" => g.fails.push(n(1)?),
                "C" => g.columns.push(Column { name: f[1].to_owned(), hash: n(6)? as u64, reference: f[7].to_owned(), places: f[8].to_owned(), given: f[9] == "1", visible_from: n(10).unwrap_or_default(), needs_drop: f[2] == "1", writable: f[3] == "1", enters: State::of(f[4]),
                    states: f[5].split(' ').map(State::of).collect(), idle: BTreeSet::new(), stopped: BTreeSet::new(), marks: Vec::new() }),
                "M" => g.columns.last_mut()?.marks.push(Mark { node: n(1)?, what: f[2].to_owned(), exit: match f.get(3).copied() { Some("normal")=>Occurs::Only(None),Some(k) if !k.is_empty()=>Occurs::Only(Some(n(3)?)),_=>Occurs::Every } }),
                _ => return None,
            }
        }
        Some(g)
    }
}
#[allow(dead_code)] // (For the command-line driver.)
pub fn debug_rows(g: &Graph) {
    let u = unroll(g);
    for (i, (n, r)) in u.nodes.iter().zip(rows(g, &u)).enumerate() {
        println!("{i}\t{}\t{:?}\trow {r}\town {}\t{:?}\t-> {:?}", g.nodes[n.0].label, u.kinds[i].1, u.kinds[i].0, n.1, u.edges.iter().filter(|e| e.0 == i).map(|e| e.1).collect::<Vec<_>>());
    }
}
