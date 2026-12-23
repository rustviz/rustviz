//! What the questions look up, worked out once per function: the events of a
//! variable, a point, a row or a loan, the blocks that mention a variable,
//! and the graph's straight pieces. (Every mark asks for some of them, and a
//! function twice as long has twice as many marks and events.)
use super::paths::Point;
use super::*;
use crate::facts::schema::LoanSource;
use crate::facts::{Fact, Lent, LentKind};
use rustc_data_structures::fx::FxHashMap;
use rustc_index::IndexVec;
use rustc_middle::mir::{visit::Visitor, Local, START_BLOCK};
use std::collections::BTreeSet;

type List = Vec<u32>;

#[derive(Default)]
pub(super) struct Index<'a> {
    /// Each event's point; the events by point, instruction, place's variable
    /// and the call they go to, always in their own order.
    pub points: Vec<Point>,
    on: FxHashMap<Point, List>,
    at: FxHashMap<Location, List>,
    of: FxHashMap<Local, List>,
    to_call: FxHashMap<Location, List>,
    /// Per loan: where it is made, where it ends, and what the facts know of it.
    borrow: FxHashMap<usize, u32>,
    ends: FxHashMap<usize, List>,
    loans: FxHashMap<usize, u32>,
    /// The loans by the variable they borrow from (without a place: `None`).
    lenders: FxHashMap<Option<Local>, List>,
    /// The rows an instruction belongs to.
    rows: FxHashMap<Location, Vec<usize>>,
    /// Per column: each loan that restricts it somewhere, as it is first met,
    /// and every kind it restricts it in.
    lent: FxHashMap<&'a str, (Vec<&'a Lent>, Vec<(usize, bool)>)>,
    /// The blocks that mention a variable.
    mentions: IndexVec<Local, Vec<BasicBlock>>,
}

struct Mentions { here: BasicBlock, all: IndexVec<Local, Vec<BasicBlock>> }
impl<'tcx> Visitor<'tcx> for Mentions {
    fn visit_local(&mut self, l: Local, _: rustc_middle::mir::visit::PlaceContext, _: Location) {
        if self.all[l].last() != Some(&self.here) { self.all[l].push(self.here); }
    }
}

/// The parts of the graph that run one block after the other.
pub(super) struct Pieces {
    /// Each block's piece, and its place in it. (None: nothing comes there.)
    pub of: IndexVec<BasicBlock, Option<(usize, usize)>>,
    pub blocks: Vec<Vec<BasicBlock>>,
}

impl<'a> Account<'a, '_> {
    pub(super) fn index(&self) -> Index<'a> {
        let mut x = Index { mentions: IndexVec::from_elem(vec![], &self.body.local_decls), ..Default::default() };
        for (n, e) in self.events.iter().enumerate() {
            let (n, point) = (n as u32, self.point_of(e.ev));
            x.points.push(point);
            x.on.entry(point).or_default().push(n);
            x.at.entry(e.ev.occurrence.at).or_default().push(n);
            if let Some(p) = &e.ev.place { x.of.entry(p.local).or_default().push(n); }
            if let Some(crate::facts::FactDest::Call(c)) = &e.ev.dest { x.to_call.entry(*c).or_default().push(n); }
            match e.ev.fact {
                Fact::Borrow { loan, .. } => { x.borrow.entry(loan).or_insert(n); }
                Fact::BorrowEnd { loan, .. } => x.ends.entry(loan).or_default().push(n),
                _ => {}
            }
        }
        for (n, l) in self.facts.loans.iter().enumerate() {
            if matches!(l.source, LoanSource::Borrow | LoanSource::Temporary | LoanSource::Untracked) { x.loans.entry(l.loan).or_insert(n as u32); }
            x.lenders.entry(l.lender_place.as_ref().map(|p| p.local)).or_default().push(n as u32);
        }
        for (row, all) in &self.points { for l in all { x.rows.entry(*l).or_default().push(*row); } }
        let mut met: BTreeSet<(&str, usize)> = BTreeSet::new();
        for s in self.facts.rows.iter().map(|r| &r.after).chain(self.facts.row_plan_points.values()).chain(self.facts.segment_points.values()) {
            for (column, all) in &s.lent {
                for l in all.iter().filter(|l| l.kind != LentKind::Reserved) {
                    let (first, kinds) = x.lent.entry(column.as_str()).or_default();
                    if met.insert((column.as_str(), l.loan)) { first.push(l); }
                    let kind = (l.loan, l.kind.is_exclusive());
                    if !kinds.contains(&kind) { kinds.push(kind); }
                }
            }
        }
        let mut m = Mentions { here: START_BLOCK, all: std::mem::take(&mut x.mentions) };
        for (b, d) in self.body.basic_blocks.iter_enumerated() { m.here = b; m.visit_basic_block_data(b, d); }
        x.mentions = m.all;
        x
    }

    fn listed<'s>(&'s self, l: Option<&'s List>) -> impl DoubleEndedIterator<Item = &'s Event<'a>> + Clone {
        let events: &'s [Event<'a>] = &self.events;
        l.into_iter().flatten().map(move |n| &events[*n as usize])
    }
    /// The events on the places of a variable.
    pub(super) fn events_of(&self, l: Local) -> impl DoubleEndedIterator<Item = &Event<'a>> + Clone { self.listed(self.index.of.get(&l)) }
    /// The events of an instruction.
    pub(super) fn events_at(&self, l: Location) -> impl DoubleEndedIterator<Item = &Event<'a>> + Clone { self.listed(self.index.at.get(&l)) }
    /// The events at a point.
    pub(super) fn events_on(&self, p: Point) -> impl DoubleEndedIterator<Item = &Event<'a>> + Clone { self.listed(self.index.on.get(&p)) }
    /// The events that may be meant by an instruction: its own, and those
    /// that go to it.
    pub(super) fn events_about(&self, l: Location) -> Vec<&Event<'a>> {
        let mut all: List = self.index.at.get(&l).into_iter().chain(self.index.to_call.get(&l)).flatten().copied().collect();
        all.sort_unstable();
        all.dedup();
        all.into_iter().map(|n| &self.events[n as usize]).collect()
    }
    /// The events of a row. (They are sorted by it.)
    pub(super) fn events_in(&self, row: usize) -> &[Event<'a>] {
        let from = self.events.partition_point(|e| e.row < row);
        &self.events[from..from + self.events[from..].partition_point(|e| e.row == row)]
    }
    /// The borrow that makes a loan.
    pub(super) fn borrow_of(&self, loan: usize) -> Option<&Event<'a>> { self.index.borrow.get(&loan).map(|n| &self.events[*n as usize]) }
    /// Where a loan ends.
    pub(super) fn ends_of(&self, loan: usize) -> impl DoubleEndedIterator<Item = &Event<'a>> + Clone { self.listed(self.index.ends.get(&loan)) }
    pub(super) fn known_loan(&self, loan: usize) -> Option<&'a crate::facts::LoanInfo> { self.index.loans.get(&loan).map(|n| &self.facts.loans[*n as usize]) }
    /// The loans of the places of a variable.
    pub(super) fn loans_from(&self, l: Option<Local>) -> impl Iterator<Item = &'a crate::facts::LoanInfo> + '_ {
        let loans = &self.facts.loans;
        self.index.lenders.get(&l).into_iter().flatten().map(move |n| &loans[*n as usize])
    }
    /// The first row in this range that an instruction belongs to.
    pub(super) fn row_among(&self, l: Location, rows: impl std::ops::RangeBounds<usize>) -> Option<usize> { self.index.rows.get(&l)?.iter().copied().find(|r| rows.contains(r)) }
    pub(super) fn ever_lent(&self, column: &str) -> Option<&(Vec<&'a Lent>, Vec<(usize, bool)>)> { self.index.lent.get(column) }
    /// The blocks that mention a variable.
    pub(super) fn mentions(&self, l: Local) -> &[BasicBlock] { &self.index.mentions[l] }

    pub(super) fn pieces(&self) -> &Pieces {
        self.memo.pieces.get_or_init(|| {
            let blocks = &self.body.basic_blocks;
            let mut into = IndexVec::from_elem(0usize, blocks);
            for b in blocks.indices() { for n in self.ways_on(b) { into[*n] += 1; } }
            // (A test that is known to go one way is still a place where a
            // question can hear which arm was taken.)
            let tests: BTreeSet<BasicBlock> = self.facts.switches.iter().map(|s| s.edge.switch.block).collect();
            let on = |b: BasicBlock| match self.ways_on(b) { [n] if into[*n] == 1 && *n != START_BLOCK && *n != b && !tests.contains(&b) => Some(*n), _ => None };
            let inner: BTreeSet<BasicBlock> = blocks.indices().filter_map(on).collect();
            let mut out = Pieces { of: IndexVec::from_elem(None, blocks), blocks: vec![] };
            for head in blocks.indices().filter(|b| !inner.contains(b)) {
                let mut all = vec![head];
                while let Some(n) = on(*all.last().unwrap()) { all.push(n); }
                for (i, b) in all.iter().enumerate() { out.of[*b] = Some((out.blocks.len(), i)); }
                out.blocks.push(all);
            }
            out
        })
    }
}
