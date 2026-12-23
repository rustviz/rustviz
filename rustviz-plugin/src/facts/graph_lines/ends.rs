//! Where each loan ends, and which column used it there last: from the borrow
//! checker alone. A loan ends behind the last instruction it is live at. A
//! column holds it if the reference went there (`carried`), and used it last if
//! something on that row does something to it.
//! (`println!("{r}")` reads `r` a few instructions before it prints.)
use super::barred::live_ends;
use super::carried::Loans;
use super::states::{Access, Act};
use crate::facts::exec::Reach;
use crate::facts::graph::View;
use crate::facts::left::is_part;
use crate::facts::schema::PlaceId;
use rustc_borrowck::consumers::BodyWithBorrowckFacts;
use rustc_middle::mir::{BasicBlock, Body, Location, StatementKind, TerminatorKind};
use rustc_middle::ty::TyCtxt;
use std::collections::{BTreeMap, BTreeSet};

/// The end of one loan at a column that holds it. (`by`: the holder's last
/// use. `made`: where the loan starts. `held`: every column that can hold it.)
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct End { pub made: Location, pub mutable: bool, pub at: Location, pub by: Location, pub holder: PlaceId, pub lender: PlaceId, pub loan: usize, pub held: BTreeSet<PlaceId> }

/// A loan from a column, and every column that ever holds it. (`puts`: where
/// each gets it. `on`: from one of these to another, where that one has it from it.)
#[derive(Clone, Debug)]
pub(crate) struct Held { pub on: Vec<(PlaceId, PlaceId, Location)>, pub loan: Option<usize>, pub made: Location, pub mutable: bool, pub lender: PlaceId, pub by: BTreeSet<PlaceId>, pub puts: Vec<(PlaceId, Location)> }

/// Every loan of a column that another one holds; and every `&` in a column that
/// is passed on, which is no loan of it.
pub(super) fn held(count: usize, loans: &Loans<'_, '_>, column: &dyn Fn(&PlaceId) -> Option<PlaceId>) -> Vec<Held> {
    (0..count).filter_map(|loan| Some(Held { loan: Some(loan), made: loans.data(loan).reserve_location(), mutable: loans.mutable(loan), lender: column(&loans.lent(loan))?, by: loans.holders(loan, column), puts: loans.puts(loan, column), on: loans.passes_on(loan, column) })).chain(loans.passed(column)).filter(|h| !h.by.is_empty()).collect()
}

/// From each block to the next ones, but for the loops' ways round.
#[derive(Clone, Debug, Default)]
pub(crate) struct Onward { next: BTreeMap<BasicBlock, Vec<BasicBlock>>, reach: std::cell::OnceCell<std::rc::Rc<Reach>> }
impl From<BTreeMap<BasicBlock, Vec<BasicBlock>>> for Onward { fn from(next: BTreeMap<BasicBlock, Vec<BasicBlock>>) -> Self { Onward { next, reach: Default::default() } } }
impl Onward {
    fn after(&self, b: BasicBlock) -> &[BasicBlock] { self.next.get(&b).map_or(&[], Vec::as_slice) }
    /// Whether one path goes from one instruction to another, without another
    /// round of a loop.
    pub(crate) fn leads(&self, from: Location, to: Location) -> bool {
        if from.block == to.block { return from.statement_index <= to.statement_index; }
        self.reach.get_or_init(|| std::rc::Rc::new(Reach::on(&self.next))).has(from.block, to.block)
    }
}

/// The instructions right behind one.
fn behind(body: &Body<'_>, l: Location) -> Vec<Location> {
    if l.statement_index < body[l.block].statements.len() { vec![l.successor_within_block()] }
    else { View::CheckedNormal.successors(body, l.block).into_iter().map(|b| b.start_location()).collect() }
}

/// `column`: the column a place is in.
pub(super) fn ends<'tcx>(tcx: TyCtxt<'tcx>, bwf: &BodyWithBorrowckFacts<'tcx>, loans: &Loans<'_, 'tcx>, onward: &Onward, accesses: &[Access], column: &dyn Fn(&PlaceId) -> Option<PlaceId>, row: &dyn Fn(Location) -> Option<usize>) -> Vec<End> {
    // (A guard is used last where it is dropped.)
    let drops = bwf.body.basic_blocks.iter_enumerated().filter_map(|(block, data)| match &data.terminator().kind {
        TerminatorKind::Drop { place, .. } => Some((PlaceId::new(tcx, *place), Location { block, statement_index: data.statements.len() })),
        _ => None,
    });
    let mut used: BTreeMap<usize, Vec<(PlaceId, Location)>> = BTreeMap::new();
    for (p, at) in accesses.iter().map(|a| (a.place.clone(), a.at)).chain(drops) { if let Some(r) = row(at) { used.entry(r).or_default().push((p, at)); } }
    // The blocks from which the function still returns.
    let mut returns: BTreeSet<BasicBlock> = bwf.body.basic_blocks.iter_enumerated().filter(|(_, d)| matches!(d.terminator().kind, TerminatorKind::Return)).map(|(b, _)| b).collect();
    loop {
        let more: Vec<BasicBlock> = bwf.body.basic_blocks.indices().filter(|b| !returns.contains(b) && View::CheckedNormal.successors(&bwf.body, *b).iter().any(|s| returns.contains(s))).collect();
        if more.is_empty() { break; }
        returns.extend(more);
    }
    let mut out = BTreeSet::new();
    let (ends, live) = live_ends(tcx, bwf);
    // Whether a loan that ends behind one point is live again where the row is
    // left: another way through the row keeps it.
    let kept = |loan: usize, p: Location, q: Location| {
        let (mut met, mut work) = (BTreeSet::new(), vec![q]);
        while let Some(l) = work.pop() {
            if !met.insert(l) { continue; }
            if row(l).is_some_and(|r| Some(r) != row(p)) { if live.get(&l).is_some_and(|all| all.contains(&loan)) { return true; } continue; }
            if l.statement_index < bwf.body[l.block].statements.len() { work.push(l.successor_within_block()); }
            else { work.extend(onward.after(l.block).iter().map(|b| b.start_location())); }
        }
        false
    };
    // Whether a column has a use behind an instruction, before its variable gets
    // a new value or is gone.
    let mut acts: BTreeMap<Location, Vec<&Access>> = BTreeMap::new();
    for a in accesses { acts.entry(a.at).or_default().push(a); }
    let used_behind = |holder: &PlaceId, by: Location| {
        let whole = |l: Location| acts.get(&l).is_some_and(|all| all.iter().any(|a| a.act == Act::Store && a.place == PlaceId::local(holder.local)));
        let (mut met, mut work) = (BTreeSet::new(), behind(&bwf.body, by));
        while let Some(l) = work.pop() {
            if !met.insert(l) { continue; }
            if acts.get(&l).is_some_and(|all| all.iter().any(|a| (a.act != Act::Store || !a.place.projection.is_empty()) && a.place.local == holder.local)) { return true; }
            if whole(l) || matches!(bwf.body[l.block].statements.get(l.statement_index).map(|s| &s.kind), Some(StatementKind::StorageDead(v)) if *v == holder.local) { continue; }
            work.extend(behind(&bwf.body, l));
        }
        false
    };
    // One that is done with the loan while a value without a column still keeps
    // it when the row is left (a loop that could go on) doesn't give it back.
    let kept_on = |loan: usize, holder: &PlaceId, by: Location, all: &BTreeSet<PlaceId>| behind(&bwf.body, by).into_iter().any(|q| kept(loan, by, q))
        && !used_behind(holder, by) && !acts.get(&by).is_some_and(|all| all.iter().any(|a| a.act == Act::Move && a.place.local == holder.local))
        // (Or one that has it, or gets it there, and uses it further on.)
        && !accesses.iter().any(|a| (a.act != Act::Store || !a.place.projection.is_empty()) && a.at != by && onward.leads(by, a.at) && all.iter().any(|h| h != holder && h.local == a.place.local));
    for (loan, points) in ends {
        let Some(lender) = column(&loans.lent(loan)) else { continue };
        let all = loans.holders(loan, column);
        // (None ends for the reader on the way into a panic: where an `assert!`
        // fails, another way goes on.)
        let on = |l: Location| View::CheckedNormal.successors(&bwf.body, l.block).into_iter().any(|b| returns.contains(&b));
        for at in points.into_iter().filter(|(p, q)| returns.is_empty() || returns.contains(&p.block) && (returns.contains(&q.block) || !on(*p))).filter(|(p, q)| !kept(loan, *p, *q)).map(|p| p.0) {
            let on_row = row(at).and_then(|r| used.get(&r)).into_iter().flatten().filter(|(_, by)| *by == at || onward.leads(*by, at));
            let holders: Vec<(PlaceId, Location)> = on_row.filter_map(|(place, by)| { let holder = loans.holder(loan, place)?; (loans.has(loan, &holder, *by) || loans.gets(loan, &holder, *by)).then_some(())?; Some((column(&holder)?, *by)) }).filter(|(h, _)| !is_part(h, &lender) && !is_part(&lender, h)).collect();
            // (Of those that had it on this row, the ones that have it still where
            // it ends. If none has, the last one that gave it away: to a call.)
            let still: Vec<&(PlaceId, Location)> = holders.iter().filter(|(h, _)| loans.has(loan, h, at) || loans.gets(loan, h, at)).collect();
            let last: Vec<&(PlaceId, Location)> = if still.is_empty() { holders.iter().filter(|(_, by)| !holders.iter().any(|(_, o)| o != by && onward.leads(*by, *o))).collect() } else { still };
            for (holder, by) in last {
                // (The part gives it back, not the whole as well.)
                if holders.iter().any(|(part, _)| part != holder && is_part(part, holder)) || kept_on(loan, holder, *by, &all) { continue; }
                out.insert(End { made: loans.data(loan).reserve_location(), mutable: loans.mutable(loan), at, by: *by, holder: holder.clone(), lender: lender.clone(), loan, held: all.clone() });
            }
        }
    }
    out.into_iter().collect()
}
