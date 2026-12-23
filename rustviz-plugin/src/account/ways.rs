//! A fact always carries its paths. A question walks the real graph (no
//! imaginary edges, no panics) with its value in hand, so a point is
//! reached once per value and never with all values merged. The grammar
//! gets `Told` and has to say what happens when the paths differ.
use super::paths::Point;
use super::points::{Map, To};
use super::*;
use crate::facts::{left::{Parts, ToDrop, GONE, OTHER, THERE}, type_parts, EndProjection, Fact};
use rustc_middle::mir::{BasicBlock, Local, START_BLOCK};
use std::collections::BTreeSet;

/// A place to ask at: just before an instruction, or on the edge that
/// leaves it to this block.
pub(crate) type Spot = (Location, Option<BasicBlock>);

/// Which of the paths: "When the condition on L4 is true, ".
#[derive(Clone, PartialEq, Eq, Debug)]
pub(crate) struct Case(String);
impl Case {
    /// The words themselves. (Only this file can make them: see `ways_of`.)
    pub fn words(&self) -> &str { &self.0 }
    /// For a mark on another line than what happened: that line first.
    pub fn on_line(line: usize, more: Option<&Case>) -> Self { Case(format!("On L{line}, {}", more.filter(|w| !w.0.starts_with("In this arm")).map_or(String::new(), |w| format!("{}, ", w.clause())))) }
    #[cfg(test)]
    pub fn of_a_test(words: &str) -> Self { Case(words.to_owned()) }
    /// The way of a `?` that leaves the function.
    pub fn early() -> Self { Case("When ? returns early, ".into()) }
    /// Behind a `for` loop: `all`: it ran to its end, no `break` leaves it.
    pub fn behind_the_loop(all: bool) -> Self { Case(if all { "After the last pass, " } else { "After the loop, " }.into()) }
    /// Once the loop asks for no more: what ends there ends for good.
    pub fn after_a_loop(&self) -> bool { self.0.starts_with("After the l") }
    /// For the middle of a sentence.
    pub fn clause(&self) -> String {
        let s = self.0.trim_end_matches(", ");
        format!("{}{}", s[..1].to_lowercase(), &s[1..])
    }
}

/// One question's answer at one place.
#[derive(Clone, Debug)]
pub(crate) enum Told<V> {
    /// The same on every path.
    One(V),
    /// One test, named in the source, decides.
    Split(Vec<(Case, V)>),
    /// The paths differ, and no short name tells them apart.
    Mixed(BTreeSet<V>),
}
impl<V: Ord + Clone> Told<V> {
    /// Every value some path has.
    pub fn any(&self) -> Vec<&V> {
        match self {
            Told::One(v) => vec![v],
            Told::Split(c) => c.iter().map(|c| &c.1).collect(),
            Told::Mixed(m) => m.iter().collect(),
        }
    }
}

/// What a walk carries (`State`) and what of it is asked (`Value`).
pub(crate) trait Question {
    type State: Ord + Clone;
    type Value: Ord + Clone;
    fn start(&self) -> Self::State;
    fn pass(&self, at: Point, s: &mut Self::State);
    fn answer(&self, s: &Self::State) -> Self::Value;
    /// The blocks in which something can change the state. (`None`: in any.)
    fn acts(&self) -> Option<Vec<BasicBlock>>;
    /// A whole straight piece at once, if the answer has a short way for it.
    /// (Never the piece the spot is in.)
    fn along(&self, _piece: usize, _s: &mut Self::State) -> bool { false }
}

/// What a place holds.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub(crate) enum Content {
    Empty,
    Has,
    /// Moved out on this row.
    Moved(usize),
    /// These parts of it moved out.
    Parts(BTreeSet<(PlaceId, String)>),
}
pub(super) struct Contents { given: bool, does: BTreeMap<Point, Vec<Does>> }
enum Does { Fill, Refill(PlaceId), Leave(usize), Part(PlaceId, String), End }
impl Question for Contents {
    type State = Content;
    type Value = Content;
    fn start(&self) -> Content { if self.given { Content::Has } else { Content::Empty } }
    fn pass(&self, at: Point, s: &mut Content) {
        for d in self.does.get(&at).into_iter().flatten() {
            match d {
                Does::Fill => *s = Content::Has,
                Does::End => *s = Content::Empty,
                Does::Leave(row) => *s = Content::Moved(*row),
                Does::Part(q, w) => match s {
                    Content::Parts(p) => { p.insert((q.clone(), w.clone())); }
                    Content::Has => *s = Content::Parts(BTreeSet::from([(q.clone(), w.clone())])),
                    _ => {}
                },
                Does::Refill(q) => if let Content::Parts(p) = s {
                    p.retain(|(o, _)| !q.contains(o));
                    if p.is_empty() { *s = Content::Has; }
                },
            }
        }
    }
    fn answer(&self, s: &Content) -> Content { s.clone() }
    fn acts(&self) -> Option<Vec<BasicBlock>> { Some(self.does.keys().map(|p| p.0.block).collect()) }
}

/// A loan with its place in the graph.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct Span { pub made: Point, pub ends: Vec<Point> }
/// Which of these loans are there.
struct Loans<'q> { of: &'q [Span] }
impl Question for Loans<'_> {
    type State = u64;
    type Value = bool;
    fn start(&self) -> u64 { 0 }
    fn pass(&self, at: Point, s: &mut u64) { loans(self.of, at, s); }
    fn answer(&self, s: &u64) -> bool { *s != 0 }
    fn acts(&self) -> Option<Vec<BasicBlock>> { Some(blocks_of(self.of)) }
}
fn blocks_of(spans: &[Span]) -> Vec<BasicBlock> { spans.iter().flat_map(|s| s.ends.iter().chain([&s.made])).map(|p| p.0.block).collect() }
fn loans(of: &[Span], at: Point, s: &mut u64) {
    for (i, l) in of.iter().enumerate() { if l.ends.contains(&at) { *s &= !(1 << i); } }
    for (i, l) in of.iter().enumerate() { if l.made == at { *s |= 1 << i; } }
}

/// What a drop of this place finds on each way.
struct Remains<'q, 'a, 'tcx> { account: &'q Account<'a, 'tcx>, of: &'q PlaceId, mine: Vec<bool> }
impl Remains<'_, '_, '_> {
    /// The value has another variant than those with parts that ever move out:
    /// is there something to drop in it (`Err(e)`, never looked into)?
    fn other_variant(&self, p: &Parts) -> ToDrop {
        let a = self.account;
        let Some(rustc_middle::ty::TyKind::Adt(d, args)) = a.ty(self.of).map(|t| t.kind()) else { return ToDrop::Nothing };
        if !d.is_enum() { return ToDrop::Nothing; }
        let (mut known, mut other) = (BTreeSet::new(), false);
        for (i, m) in a.moves.move_paths.iter_enumerated().filter(|(i, _)| self.mine[i.as_usize()]) {
            let q = PlaceId::new(a.tcx, m.place);
            if !self.of.contains(&q) { continue; }
            if let Some(EndProjection::Downcast(v)) = q.projection.get(self.of.projection.len()) { known.insert(*v); other |= p[i] & OTHER != 0; }
        }
        if !other { return ToDrop::Nothing; }
        let needs: Vec<bool> = d.variants().iter_enumerated().filter(|(v, _)| !known.contains(&v.as_usize()))
            .map(|(_, v)| v.fields.iter().any(|f| type_parts::field_ty(a.tcx, a.body, f, args).needs_drop(a.tcx, a.body.typing_env(a.tcx)))).collect();
        if needs.is_empty() || !needs.contains(&true) { ToDrop::Nothing } else if needs.contains(&false) { ToDrop::Perhaps } else { ToDrop::Whole }
    }
    /// (What is left of other variables makes no other way.)
    fn only(&self, mut p: Parts) -> Vec<u8> { for (x, mine) in p.iter_mut().zip(&self.mine) { if !mine { *x = 0; } } p.raw }
}
impl Question for Remains<'_, '_, '_> {
    type State = Vec<u8>;
    /// With whether a part of it moved out: else only its variant has nothing.
    type Value = (ToDrop, bool);
    fn start(&self) -> Vec<u8> { self.only(self.account.left.start()) }
    fn acts(&self) -> Option<Vec<BasicBlock>> { Some(self.account.mentions(self.of.local).to_vec()) }
    fn pass(&self, at: Point, s: &mut Vec<u8>) {
        let mut p = Parts::from_raw(std::mem::take(s));
        match at { (l, None) => self.account.left.pass(l, &mut p), (l, Some(to)) => self.account.left.edge(l, to, &mut p) }
        *s = self.only(p);
    }
    fn answer(&self, s: &Vec<u8>) -> (ToDrop, bool) {
        let p = Parts::from_raw(s.clone());
        // (A part rustc doesn't follow by itself has gone with what it is a part of.)
        let around = self.account.moves.move_paths.iter_enumerated().filter(|(i, m)| self.mine[i.as_usize()] && PlaceId::new(self.account.tcx, m.place).contains(self.of)).max_by_key(|(_, m)| m.place.projection.len());
        let mut gone = around.is_some_and(|(i, _)| p[i] & GONE != 0);
        for (i, m) in self.account.moves.move_paths.iter_enumerated().filter(|(i, _)| self.mine[i.as_usize()]) {
            if !self.of.contains(&PlaceId::new(self.account.tcx, m.place)) || p[i] & GONE == 0 { continue; }
            gone = true;
        }
        // (A Box with its value is dropped, whatever that is. An empty one is only freed: nothing to tell.)
        let empty = |i: rustc_mir_dataflow::move_paths::MovePathIndex| { let mut c = self.account.moves.move_paths[i].first_child; while let Some(k) = c { if p[k] & GONE != 0 { return true; } c = self.account.moves.move_paths[k].next_sibling; } false };
        let boxed = || self.account.moves.move_paths.iter_enumerated().any(|(i, m)| self.mine[i.as_usize()] && p[i] == THERE && !empty(i) && self.of.contains(&PlaceId::new(self.account.tcx, m.place)) && m.place.ty(self.account.body, self.account.tcx).ty.is_box());
        match self.account.left.to_drop(self.of, &p) { ToDrop::Nothing if boxed() => (if gone { ToDrop::Rest } else { ToDrop::Whole }, gone), ToDrop::Nothing if !gone => (self.other_variant(&p), false), d => (d, gone) }
    }
}

/// Where the references in a place point.
struct Targets<'q, 'a, 'tcx> { account: &'q Account<'a, 'tcx>, of: &'q PlaceId, slice: BTreeSet<Local> }
impl Question for Targets<'_, '_, '_> {
    type State = Map;
    type Value = BTreeSet<BTreeSet<To>>;
    fn start(&self) -> Map { Map::new() }
    fn pass(&self, at: Point, s: &mut Map) { self.account.trace(at, s, &self.slice); }
    fn answer(&self, s: &Map) -> Self::Value { self.account.contents(s, self.of) }
    fn acts(&self) -> Option<Vec<BasicBlock>> { Some(self.slice.iter().flat_map(|l| self.account.mentions(*l)).copied().collect()) }
}

/// Of these lenders the ones with a loan, and where a value points.
struct Borrows<'q, 'a, 'tcx> { targets: Targets<'q, 'a, 'tcx>, of: &'q [Vec<Span>] }
impl Question for Borrows<'_, '_, '_> {
    type State = (Vec<u64>, Map);
    type Value = (BTreeSet<usize>, BTreeSet<BTreeSet<To>>);
    fn start(&self) -> Self::State { (vec![0; self.of.len()], Map::new()) }
    fn pass(&self, at: Point, s: &mut Self::State) { for (i, l) in self.of.iter().enumerate() { loans(l, at, &mut s.0[i]); } self.targets.pass(at, &mut s.1); }
    fn answer(&self, s: &Self::State) -> Self::Value { ((0..self.of.len()).filter(|i| s.0[*i] != 0).collect(), self.targets.answer(&s.1)) }
    fn acts(&self) -> Option<Vec<BasicBlock>> { let mut all = self.targets.acts()?; for l in self.of { all.extend(blocks_of(l)); } Some(all) }
}

/// The loans there are, each with the variables that point to its place.
struct Held<'q, 'a, 'tcx> { account: &'q Account<'a, 'tcx>, of: &'q [Span], lenders: &'q [PlaceId], holders: &'q [PlaceId], slice: BTreeSet<Local> }
impl Question for Held<'_, '_, '_> {
    type State = (u64, Map);
    type Value = BTreeSet<(PlaceId, BTreeSet<usize>, BTreeSet<usize>)>;
    fn start(&self) -> Self::State { (0, Map::new()) }
    fn pass(&self, at: Point, s: &mut Self::State) { loans(self.of, at, &mut s.0); self.account.trace(at, &mut s.1, &self.slice); }
    fn answer(&self, s: &Self::State) -> Self::Value {
        let sets: Vec<_> = self.holders.iter().map(|h| self.account.contents(&s.1, h)).collect();
        (0..self.of.len()).filter(|i| s.0 & (1 << i) != 0).map(|i| {
            let p = &self.lenders[i];
            let means = self.account.resolve(&s.1, p);
            let hits = |t: &To| matches!(t, To::At(q) | To::In(q) if q.contains(p) || p.contains(q) || means.iter().any(|m| matches!(m, To::At(m) if q.contains(m) || m.contains(q))));
            let to = (0..sets.len()).filter(|h| sets[*h].iter().any(|s| s.iter().any(hits))).collect();
            // (A value nobody can look into: its lifetime alone names the place. One made from
            // another's value has what that one has.)
            let through = |q: &PlaceId| self.account.contents(&s.1, q).iter().any(|s| s.iter().any(hits));
            let tied = (0..sets.len()).filter(|h| sets[*h].iter().any(|s| s.iter().any(|t| matches!(t, To::Unknown | To::Tied) || matches!(t, To::Via(q) if q.contains(p) || p.contains(q) || through(q))))).collect();
            (p.clone(), to, tied)
        }).collect()
    }
    fn acts(&self) -> Option<Vec<BasicBlock>> { let mut all = blocks_of(self.of); all.extend(self.slice.iter().flat_map(|l| self.account.mentions(*l))); Some(all) }
}

impl<'a, 'tcx> Account<'a, 'tcx> {
    /// All values that reach the spot, each with a mark `X` of its path.
    /// `put` sees every edge at which paths part or meet, and those out of
    /// `seen_at`.
    fn arrive<Q: Question, X: Ord + Clone>(&self, q: &Q, mark: X, put: &dyn Fn(BasicBlock, BasicBlock, &mut X), seen_at: Option<BasicBlock>, spot: Spot) -> Option<BTreeSet<(Q::Value, X)>> {
        // (Of a straight piece only the blocks in which something happens.)
        let pieces = self.pieces();
        let acts = q.acts();
        let mut stops: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
        for b in acts.iter().flatten().copied().chain([spot.0.block]).chain(seen_at) { if let Some((p, i)) = pieces.of[b] { stops.entry(p).or_default().push(i); } }
        for s in stops.values_mut() { s.sort_unstable(); s.dedup(); }
        let mut out = BTreeSet::new();
        let mut seen = BTreeSet::new();
        let mut work = vec![(pieces.of[START_BLOCK]?.0, q.start(), mark)];
        while let Some(now) = work.pop() {
            if seen.contains(&now) { continue; }
            if seen.len() > 3000 { self.gave_up.set(self.gave_up.get() + 1); return None; }
            seen.insert(now.clone());
            let (p, mut s, mut x) = now;
            let blocks = &pieces.blocks[p];
            let at_once = ![Some(spot.0.block), seen_at].into_iter().flatten().any(|b| pieces.of[b].is_some_and(|o| o.0 == p)) && q.along(p, &mut s);
            crate::work::work(crate::work::Work::Ways, 1 + if at_once { 0 } else if acts.is_some() { stops.get(&p).map_or(0, Vec::len) } else { blocks.len() });
            let mut run = |i: usize| {
                let end = self.body.terminator_loc(blocks[i]);
                for statement_index in 0..=end.statement_index {
                    let l = Location { statement_index, ..end };
                    if spot == (l, None) { out.insert((q.answer(&s), x.clone())); }
                    q.pass((l, None), &mut s);
                }
                let Some(&n) = blocks.get(i + 1) else { return };
                q.pass((end, Some(n)), &mut s);
                put(end.block, n, &mut x);
                if spot == (end, Some(n)) { out.insert((q.answer(&s), x.clone())); }
            };
            if at_once {} else if acts.is_some() { stops.get(&p).into_iter().flatten().for_each(|i| run(*i)); } else { (0..blocks.len()).for_each(run); }
            let end = self.body.terminator_loc(blocks[blocks.len() - 1]);
            for &n in self.ways_on(end.block) {
                let (mut s, mut x) = (s.clone(), x.clone());
                q.pass((end, Some(n)), &mut s);
                put(end.block, n, &mut x);
                if spot == (end, Some(n)) { out.insert((q.answer(&s), x.clone())); }
                if let Some((p, _)) = pieces.of[n] { work.push((p, s, x)); }
            }
        }
        Some(out)
    }

    /// The answer at the spot, for a text on this row. Nothing if no path
    /// comes here, or if there are too many different ones to tell.
    pub(super) fn ask<Q: Question>(&self, q: &Q, spot: Spot, row: usize) -> Option<Told<Q::Value>> {
        let all: BTreeSet<Q::Value> = self.arrive(q, (), &|_, _, _| {}, None, spot)?.into_iter().map(|v| v.0).collect();
        if all.len() == 1 { return all.into_iter().next().map(Told::One); }
        if all.is_empty() { return None; }
        if all.len() <= 3 { if let Some(s) = self.told_apart(q, spot, row) { return Some(Told::Split(s)); } }
        Some(Told::Mixed(all))
    }

    /// One place comes behind another within one pass of every loop.
    pub(super) fn before_next_pass(&self, from: Location, to: Location) -> bool {
        let backs: Vec<Point> = self.backs().iter().map(|&(b, h)| (self.body.terminator_loc(b), Some(h))).collect();
        self.slips(from, to, &backs)
    }
    /// The jumps back to a loop's head.
    pub(super) fn backs(&self) -> &[(BasicBlock, BasicBlock)] { self.memo.backs.get_or_init(|| self.jumps_back()) }
    fn jumps_back(&self) -> Vec<(BasicBlock, BasicBlock)> {
        let dom = self.body.basic_blocks.dominators();
        self.body.basic_blocks.indices().filter(|b| !self.body[*b].is_cleanup && !self.facts.dead_blocks.contains(b))
            .flat_map(|b| self.executable(b).into_iter().map(move |h| (b, h))).filter(|(b, h)| dom.dominates(*h, *b)).collect()
    }

    /// One test whose last outcome decides which value comes here.
    fn told_apart<Q: Question>(&self, q: &Q, spot: Spot, row: usize) -> Option<Vec<(Case, Q::Value)>> {
        let backs = self.backs();
        let dom = self.body.basic_blocks.dominators();
        let within = |s: BasicBlock, (b, h): (BasicBlock, BasicBlock)| s == h || dom.dominates(h, s) && self.slips(s.start_location(), self.body.terminator_loc(b), &[(h.start_location(), None)]);
        // Whether an edge can be on a way to the spot.
        let leads = |b: BasicBlock, n: BasicBlock| n == spot.0.block || self.comes(n, spot.0.block, false) || spot == (self.body.terminator_loc(b), Some(n));
        let mut best: Option<(usize, Vec<(Case, Q::Value)>)> = None;
        // How often a loop went round.
        let heads: BTreeSet<BasicBlock> = backs.iter().map(|b| b.1).collect();
        for h in heads {
            // (Nobody comes here after another pass.)
            if !backs.iter().any(|&(b, to)| to == h && leads(b, h)) { continue; }
            let Some(got) = self.arrive(q, false, &|b, n, x: &mut bool| if n == h { *x = backs.contains(&(b, h)) }, None, spot) else { continue };
            let of = |x: bool| got.iter().filter(|g| g.1 == x).map(|g| g.0.clone()).collect::<Vec<_>>();
            let (first, later) = (of(false), of(true));
            let ([first], [later]) = (&first[..], &later[..]) else { continue };
            let inside = backs.iter().filter(|b| b.1 == h).any(|b| within(spot.0.block, *b));
            let words = if inside { ("On the first pass, ".to_owned(), "On a later pass, ".to_owned()) } else {
                // (A `break` leaves in the middle of a pass.)
                let body: Vec<BasicBlock> = self.body.basic_blocks.indices().filter(|s| !self.body[*s].is_cleanup && backs.iter().any(|b| b.1 == h && within(*s, *b))).collect();
                let exits = body.iter().flat_map(|s| self.executable(*s)).filter(|n| !body.contains(n)).collect::<BTreeSet<_>>();
                // (A plain `loop` always runs: a `break` decides, no first test.)
                if exits.len() != 1 || self.always_enters(h) { continue; }
                use crate::row_space::RowOf;
                let Some(l) = self.line(self.tcx.row_of(self.body[h].terminator().source_info.span.source_callsite()).0) else { continue };
                (format!("When the loop on L{l} doesn’t run, "), format!("When the loop on L{l} runs, "))
            };
            return Some(vec![(Case(words.0), first.clone()), (Case(words.1), later.clone())]);
        }
        let mut tests: Vec<_> = vec![];
        for s in &self.facts.switches { if let Some(b) = s.branch { if !tests.contains(&b) { tests.push(b); } } }
        let mut outcomes: rustc_data_structures::fx::FxHashMap<rustc_hir::HirId, BTreeSet<usize>> = Default::default();
        for &(b, n, arm) in self.memo.outcomes.get_or_init(|| self.body.basic_blocks.indices().flat_map(|b| self.ways_on(b).iter().filter_map(move |&n|
            Some((b, n, self.facts.entered(self.body.terminator_loc(b), Some(n.start_location()))?)))).collect()) {
            if leads(b, n) { outcomes.entry(arm.branch).or_default().insert(arm.index); }
        }
        for t in tests {
            // (With one outcome only on the ways here, it decides nothing.)
            if outcomes.get(&t).is_none_or(|o| o.len() < 2) || self.guarded(t) { continue; }
            let of: Vec<BasicBlock> = self.facts.switches.iter().filter(|s| s.branch == Some(t)).map(|s| s.edge.switch.block).collect();
            let put = |b: BasicBlock, n: BasicBlock, x: &mut Option<usize>| {
                // A new pass has not tested yet.
                if backs.contains(&(b, n)) && of.iter().any(|s| within(*s, (b, n))) { *x = None; }
                if let Some(a) = self.facts.entered(self.body.terminator_loc(b), Some(n.start_location())).filter(|a| a.branch == t) { *x = Some(a.index); }
            };
            let Some(got) = self.arrive(q, None, &put, None, spot) else { continue };
            let mut by: BTreeMap<Q::Value, BTreeSet<usize>> = BTreeMap::new();
            let mut arms = BTreeMap::new();
            let mut fits = true;
            for (v, x) in got {
                let Some(x) = x else { fits = false; break };
                if arms.insert(x, v.clone()).is_some_and(|o| o != v) { fits = false; break; }
                by.entry(v).or_default().insert(x);
            }
            if !fits || by.len() < 2 { continue; }
            let named: Option<Vec<_>> = by.into_iter().map(|(v, arms)| Some((Case(self.arms_name(t, &arms, row, spot.0)?), v))).collect();
            let Some(named) = named else { continue };
            if best.as_ref().is_none_or(|b| arms.len() <= b.0) { best = Some((arms.len(), named)); }
        }
        best.map(|b| b.1)
    }

    /// What a place holds, on every path here.
    pub(super) fn content(&self, p: &PlaceId, spot: Spot, row: usize) -> Option<Told<Content>> {
        let key = (p.clone(), spot, row);
        if let Some(t) = self.memo.content.borrow().get(&key) { return t.clone(); }
        let t = self.contains(p, spot, row);
        self.memo.content.borrow_mut().insert(key, t.clone());
        t
    }
    fn contains(&self, p: &PlaceId, spot: Spot, row: usize) -> Option<Told<Content>> {
        let known = self.memo.does.borrow().get(p).cloned();
        let q = known.unwrap_or_else(|| { let q = std::rc::Rc::new(self.does_to(p)); self.memo.does.borrow_mut().insert(p.clone(), q.clone()); q });
        self.ask(&*q, spot, row)
    }
    /// What fills and empties the place, and where.
    fn does_to(&self, p: &PlaceId) -> Contents {
        let mut does: BTreeMap<Point, Vec<Does>> = BTreeMap::new();
        for e in self.events_of(p.local) {
            let Some(q) = &e.ev.place else { continue };
            let d = match &e.ev.fact {
                Fact::Init { .. } if q.contains(p) => Does::Fill,
                Fact::Init { .. } if p.contains(q) => Does::Refill(q.clone()),
                Fact::Move { .. } if q.contains(p) => Does::Leave(e.row),
                Fact::Move { path, .. } if p.contains(q) => Does::Part(q.clone(), path.clone()),
                _ => continue,
            };
            does.entry(self.point(e.ev)).or_default().push(d);
        }
        for (b, d) in self.mentions(p.local).iter().map(|b| (*b, &self.body[*b])) {
            for (i, s) in d.statements.iter().enumerate() {
                if matches!(s.kind, rustc_middle::mir::StatementKind::StorageDead(l) if l == p.local) { does.entry((Location { block: b, statement_index: i }, None)).or_default().push(Does::End); }
            }
        }
        // (What fills a temporary is no event.)
        if !self.facts.bindings.locals.contains_key(&p.local) {
            use rustc_middle::mir::{StatementKind, TerminatorKind};
            for (b, d) in self.mentions(p.local).iter().map(|b| (*b, &self.body[*b])) {
                for (i, s) in d.statements.iter().enumerate() { if matches!(&s.kind, StatementKind::Assign(a) if a.0.as_local() == Some(p.local)) { does.entry((Location { block: b, statement_index: i }, None)).or_default().push(Does::Fill); } }
                if matches!(&d.terminator().kind, TerminatorKind::Call { destination, .. } if destination.as_local() == Some(p.local)) { does.entry((self.body.terminator_loc(b), None)).or_default().push(Does::Fill); }
            }
        }
        // (`x = f(x)`: the value leaves before it comes.)
        for v in does.values_mut() { v.sort_by_key(|d| matches!(d, Does::Fill | Does::Refill(_))); }
        let given = (1..=self.body.arg_count).contains(&p.local.as_usize()) || self.facts.kind == crate::facts::BodyKind::Closure && p.local.as_usize() == 1;
        Contents { given, does }
    }
    /// What a drop of the place finds here, on every path. (Ways out can share
    /// one drop: `exit` is where this one left.)
    pub(super) fn to_drop(&self, p: &PlaceId, at: Location, exit: Option<Location>, row: usize) -> Option<Told<(ToDrop, bool)>> {
        let mine = self.moves.move_paths.iter().map(|m| m.place.local == p.local).collect();
        let q = Remains { account: self, of: p, mine };
        let Some(exit) = exit.filter(|e| e.block != at.block) else { return self.ask(&q, (at, None), row) };
        let all: BTreeSet<_> = self.arrive(&q, false, &|b, _, x: &mut bool| *x |= b == exit.block, Some(exit.block), (at, None))?.into_iter().filter(|v| v.1).map(|v| v.0).collect();
        if all.len() < 2 { return all.into_iter().next().map(Told::One); }
        // (Where it left, one test can still tell them apart.)
        match self.ask(&q, (exit, None), row) { Some(Told::Split(c)) if c.iter().map(|c| c.1).collect::<BTreeSet<_>>() == all => Some(Told::Split(c)), _ => Some(Told::Mixed(all)) }
    }
    /// Is one of these loans there on some path?
    pub(super) fn somewhere(&self, of: &[Span], spot: Spot) -> bool {
        of.iter().any(|s| if s.made == spot { false } else { match spot {
            (l, None) => self.goes_on(s.made, l, &s.ends),
            // (On the way out of a block: behind its last instruction.)
            (l, Some(_)) => (s.made == (l, None) || self.goes_on(s.made, l, &s.ends)) && !s.ends.contains(&(l, None)) && !s.ends.contains(&spot),
        } } || s.made == spot && spot.1.is_some())
    }
    /// Is one of these loans there?
    pub(super) fn lent(&self, of: &[Span], spot: Spot, row: usize) -> Option<Told<bool>> {
        if of.len() > 60 { return None; }
        let key = (of.to_vec(), spot, row);
        if let Some(t) = self.memo.lent.borrow().get(&key) { return t.clone(); }
        let t = self.ask(&Loans { of }, spot, row);
        self.memo.lent.borrow_mut().insert(key, t.clone());
        t
    }
    /// Where the references in a place point, each with its own set.
    pub(super) fn points(&self, p: &PlaceId, spot: Spot, row: usize) -> Option<Told<BTreeSet<BTreeSet<To>>>> {
        self.ask(&Targets { account: self, of: p, slice: self.slice_of([p.local]) }, spot, row)
    }
    /// The same, with those of these lenders that have a loan on the path.
    pub(super) fn points_lent(&self, p: &PlaceId, of: &[Vec<Span>], spot: Spot, row: usize) -> Option<Told<(BTreeSet<usize>, BTreeSet<BTreeSet<To>>)>> {
        if of.iter().any(|l| l.len() > 60) { return None; }
        self.ask(&Borrows { targets: Targets { account: self, of: p, slice: self.slice_of([p.local]) }, of }, spot, row)
    }
    /// The loans there are, and which of `holders` point to their places.
    pub(super) fn held(&self, of: &[Span], lenders: &[PlaceId], holders: &[PlaceId], spot: Spot, row: usize) -> Option<Told<BTreeSet<(PlaceId, BTreeSet<usize>, BTreeSet<usize>)>>> {
        if of.len() > 60 { return None; }
        self.ask(&Held { account: self, of, lenders, holders, slice: self.slice_of(holders.iter().chain(lenders).map(|h| h.local)) }, spot, row)
    }
}

/// On which of the ways through a mark something holds.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Ways {
    All,
    /// They part on this line: the name of those that have it.
    On(Case),
    /// They have met before, or have no name.
    May,
    Never,
}

impl Account<'_, '_> {
    /// THE WAYS. Every sentence about something that happens gets the words in
    /// front of it here: `hits` are all the places of one row where it happens.
    pub(super) fn ways_of(&self, hits: &[&Event<'_>], line: usize) -> Ways {
        let hits: Vec<&Event<'_>> = hits.iter().copied().filter(|e| !self.never_comes(e)).collect();
        if hits.is_empty() { return Ways::Never; }
        if hits.iter().all(|e| self.in_a_guard(e.ev, line)) { return Ways::All; }
        let sites: Vec<_> = hits.iter().map(|e| (Self::site(e.ev), None)).collect();
        match self.heading(&hits, line) {
            Some(h) if h.is_empty() => Ways::All,
            // (Their condition lies further up: only if nobody else comes to this line.)
            Some(h) if super::meets::past(&h) => if hits.iter().all(|e| self.point(e.ev).1.is_none()) && self.whoever_comes(line, &sites) { Ways::All } else { if super::why() { eprintln!("ACCOUNT met {line} {h} {sites:?} points {:?}", self.points.get(&line)); } Ways::May },
            Some(h) if self.guard_before(hits[0].ev, line).is_some_and(|g| h.to_lowercase().ends_with(&g.to_lowercase())) || self.guards_on(line).contains(&h) => Ways::On(Case("In this arm, ".into())),
            // (The guard refused: which arm runs instead isn't what this line shows.)
            Some(h) if h.contains(" arm on L") && hits.iter().all(|e| matches!(e.ev.fact, Fact::BorrowEnd { .. })) => Ways::May,
            Some(h) => Ways::On(Case(h)),
            None if hits.iter().all(|e| self.point(e.ev).1.is_none()) && self.whoever_comes(line, &sites) => Ways::All,
            None => { if super::why() { eprintln!("ACCOUNT may {line} {sites:?} points {:?}", self.points.get(&line)); } Ways::May }
        }
    }

    /// A line goes on from this mark on a way that has none of these events, before it or behind it.
    pub(super) fn passed_by(&self, hits: &[&Event<'_>]) -> bool {
        self.through.borrow().iter().any(|s| {
            let here = s.1.map_or(s.0, |b| b.start_location());
            !hits.iter().any(|e| { let at = Self::site(e.ev); self.before_next_pass(at, here) || self.before_next_pass(here, at) })
        })
    }
    /// The arm all of them are in, as a reader on this row calls it: "In this arm", where its pattern stands here.
    pub(super) fn own_arm(&self, hits: &[&Event<'_>], line: usize) -> Option<Case> {
        let last: Vec<_> = hits.iter().map(|e| self.arm_begun_on(e.ev, line)).collect();
        (!last.is_empty() && last.iter().all(|s| s.is_some() && *s == last[0])).then(|| Case("In this arm, ".into()))
    }

    /// One of the ways over this row leaves the scope there, by the `else` of a
    /// `let`, a `?` or an arm's `continue`: which.
    pub(super) fn who_leaves(&self, p: &PlaceId, row: usize) -> Option<Case> {
        if self.tries_on(row) { return Some(Case("When ? returns early, ".into())); }
        let last = self.scope_rows(p.local).map_or(self.facts.last_line, |r| r.1);
        let points = |rows: &dyn Fn(usize) -> bool| -> Vec<Location> { self.points.iter().filter(|(r, _)| rows(**r)).flat_map(|(_, l)| l.iter().copied()).collect() };
        let (above, below) = (points(&|r| r < row).into_iter().map(|l| (l, None)).collect::<Vec<_>>(), points(&|r| r > row && r < last));
        // (An `else { return }` has no code of its own: the way into it.)
        let named = points(&|r| r == row).into_iter().flat_map(|l| {
            let ways = if l == self.body.terminator_loc(l.block) { self.ways_on(l.block).to_vec() } else { vec![] };
            if ways.len() < 2 { vec![(l, None)] } else { ways.into_iter().map(|b| (l, Some(b.start_location()))).collect() }
        }).filter(|(l, to)| !below.iter().any(|b| self.slips(to.unwrap_or(*l), *b, &above)))
            .find_map(|(l, to)| self.steps(l, to).into_iter().rev().find(|s| self.test_row(*s) == Some(row)).and_then(|s| self.name(s, row, l)));
        if !self.guards_on(row).is_empty() { return Some(Case("In this arm, ".into())); }
        named.map(Case)
    }
    /// On this row only a `?` gives the caller a result: on the way that returns early.
    pub(super) fn only_fails(&self, row: usize) -> Option<Case> {
        use rustc_middle::mir::{StatementKind, TerminatorKind, RETURN_PLACE};
        let on = |at: Location| self.row_at(at) == row || self.tcx_end_row(at) == row;
        let own = self.body.basic_blocks.iter_enumerated().filter(|(_, b)| !b.is_cleanup).any(|(bb, b)| {
            b.statements.iter().enumerate().any(|(i, s)| matches!(&s.kind, StatementKind::Assign(a) if a.0.local == RETURN_PLACE) && on(Location { block: bb, statement_index: i }))
                || matches!(&b.terminator().kind, TerminatorKind::Call { destination, .. } if destination.local == RETURN_PLACE) && on(self.body.terminator_loc(bb)) && !b.terminator().source_info.span.is_desugaring(rustc_span::DesugaringKind::QuestionMark)
        });
        (self.tries_on(row) && !own).then(Case::early)
    }
    fn tcx_end_row(&self, at: Location) -> usize { use crate::row_space::RowOf; self.tcx.end_row_of(self.body.source_info(at).span.source_callsite()).0 }
}
