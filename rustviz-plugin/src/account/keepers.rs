//! Who keeps a loan alive, and until when, as the borrow checker has it: a
//! loan is alive at a point because a variable that is live there has a
//! lifetime in its type that contains the loan. Nothing about holders is
//! inferred from assignments, names or columns.
use super::paths::Point;
use super::ways::{Question, Span, Spot, Told};
use super::*;
use rustc_borrowck::consumers::{BodyWithBorrowckFacts, PoloniusLocationTable};
use rustc_middle::mir::Local;
use rustc_middle::ty::RegionVid;
use std::collections::BTreeSet;
use std::rc::Rc;

pub(crate) struct Alive<'a> {
    out: Rc<crate::loan_flow::LoanFlow>,
    table: &'a PoloniusLocationTable,
    /// The lifetimes a use (a drop) of the variable needs alive.
    uses: BTreeMap<Local, Vec<RegionVid>>,
    drops: BTreeMap<Local, Vec<RegionVid>>,
    /// The lifetimes that a loan's own one has to outlive.
    reach: Vec<BTreeSet<RegionVid>>,
    /// Each lifetime with those it has to outlive, wherever that is asked.
    under: BTreeMap<RegionVid, BTreeSet<RegionVid>>,
    /// The same for a lifetime that isn't a loan's of rustc's.
    others: std::cell::RefCell<BTreeMap<RegionVid, Rc<BTreeSet<RegionVid>>>>,
    /// Loans that a lifetime of the caller contains.
    caller: BTreeSet<usize>,
}
impl<'a> Alive<'a> {
    /// Where rustc's tables are asked for the loans at a spot, and for who is live.
    fn at(&self, spot: Spot) -> (crate::loan_flow::Point, crate::loan_flow::Point) {
        match spot {
            (l, None) => (self.table.start_index(l), self.table.start_index(l)),
            (l, Some(n)) => (self.table.mid_index(l), self.table.start_index(n.start_location())),
        }
    }
    pub(super) fn new<'tcx>(raw: &'a BodyWithBorrowckFacts<'tcx>) -> Option<Self> {
        let (input, table) = (raw.input_facts.as_deref()?, raw.location_table.as_ref()?);
        let by = |v: &[(Local, _)]| {
            let mut m: BTreeMap<Local, Vec<RegionVid>> = BTreeMap::new();
            for (l, o) in v { m.entry(*l).or_default().push(RegionVid::from(*o)); }
            m
        };
        let out = crate::portable::full_polonius(raw.body.source.def_id(), input);
        let free: Vec<RegionVid> = input.universal_region.iter().map(|r| RegionVid::from(*r)).collect();
        let loans = raw.borrow_set.location_map();
        let caller = loans.iter().enumerate().filter(|(_, (_, b))| free.iter().any(|f| raw.region_inference_context.eval_outlives(b.region(), *f))).map(|(i, _)| i).collect();
        let mut under: BTreeMap<RegionVid, BTreeSet<RegionVid>> = BTreeMap::new();
        for (a, b) in crate::loan_flow::anywhere(&input.subset_base) { under.entry(RegionVid::from(a)).or_default().insert(RegionVid::from(b)); }
        let reach = loans.iter().map(|(_, b)| all_under(&under, b.region())).collect();
        Some(Self { out, table, uses: by(&input.use_of_var_derefs_origin), drops: by(&input.drop_of_var_derefs_origin), reach, under, others: Default::default(), caller })
    }
    /// The variable's type has a lifetime that this one has to outlive: what is borrowed for the one can be in the other.
    pub(super) fn has_from(&self, from: RegionVid, v: Local) -> bool {
        let reach = self.others.borrow_mut().entry(from).or_insert_with(|| Rc::new(all_under(&self.under, from))).clone();
        [&self.uses, &self.drops].into_iter().filter_map(|m| m.get(&v)).flatten().any(|r| reach.contains(r))
    }
}
fn all_under(under: &BTreeMap<RegionVid, BTreeSet<RegionVid>>, from: RegionVid) -> BTreeSet<RegionVid> {
    let mut seen = BTreeSet::from([from]);
    let mut work = vec![from];
    while let Some(r) = work.pop() { for n in under.get(&r).into_iter().flatten() { if seen.insert(*n) { work.push(*n); } } }
    seen
}

/// The variables that kept the loan alive last, on the path so far. (`busy`:
/// the straight pieces in which the loan starts or ends.)
struct Last<'q, 'a, 'tcx> { account: &'q Account<'a, 'tcx>, loan: usize, span: &'q Span, busy: BTreeSet<usize> }
impl Question for Last<'_, '_, '_> {
    type State = (bool, BTreeSet<Local>);
    type Value = Option<BTreeSet<Local>>;
    fn start(&self) -> Self::State { (false, BTreeSet::new()) }
    fn pass(&self, at: Point, s: &mut Self::State) {
        if self.span.ends.contains(&at) { s.0 = false; }
        if self.span.made == at { *s = (true, BTreeSet::new()); }
        if !s.0 { return; }
        let Some(next) = self.account.just_behind(at) else { return };
        let now = self.account.keepers_by_any(self.loan, next);
        if !now.is_empty() { s.1 = now; }
    }
    fn answer(&self, s: &Self::State) -> Self::Value { s.0.then(|| s.1.clone()) }
    fn acts(&self) -> Option<Vec<BasicBlock>> { None }
    fn along(&self, piece: usize, s: &mut Self::State) -> bool {
        if self.busy.contains(&piece) { return false; }
        if s.0 { if let Some(k) = &*self.account.kept_along(self.loan, piece) { s.1.clone_from(k); } }
        true
    }
}

/// Where a variable is read, and where it gets a whole new value or ends.
struct Touches { of: Local, reads: Vec<Location>, writes: Vec<Point> }
impl<'tcx> rustc_middle::mir::visit::Visitor<'tcx> for Touches {
    fn visit_place(&mut self, p: &rustc_middle::mir::Place<'tcx>, how: rustc_middle::mir::visit::PlaceContext, at: Location) {
        use rustc_middle::mir::{visit::{MutatingUseContext as M, PlaceContext as C}, ProjectionElem};
        if p.projection.iter().any(|s| matches!(s, ProjectionElem::Index(i) if i == self.of)) { self.reads.push(at); }
        if p.local != self.of { return; }
        match how {
            C::MutatingUse(M::Store | M::Call | M::SetDiscriminant) if p.projection.is_empty() => self.writes.push((at, None)),
            // (A part gets a value: the rest isn't looked at. Through a reference it is.)
            C::MutatingUse(M::Store | M::Call | M::SetDiscriminant) if !p.projection.iter().any(|s| matches!(s, ProjectionElem::Deref)) => {}
            // (`let _ = x;` names it: the reader sees it there.)
            C::NonUse(_) | C::MutatingUse(M::Drop) => {}
            _ => self.reads.push(at),
        }
    }
    fn visit_local(&mut self, l: Local, how: rustc_middle::mir::visit::PlaceContext, at: Location) {
        use rustc_middle::mir::visit::{NonUseContext as U, PlaceContext as C};
        if l != self.of { return; }
        match how {
            C::NonUse(U::StorageDead | U::StorageLive) => self.writes.push((at, None)),
            C::NonUse(_) => {}
            _ => self.reads.push(at),
        }
    }
}

impl<'a, 'tcx> Account<'a, 'tcx> {
    fn alive(&self) -> Option<&Alive<'a>> { self.alive.as_ref() }
    /// rustc tracks this loan. (Not one through a shared reference.)
    pub(super) fn is_tracked(&self, loan: usize) -> bool { self.alive().is_some_and(|a| loan < a.reach.len()) }
    /// The loan lasts as long as the caller's own borrow.
    pub(super) fn in_the_caller(&self, loan: usize) -> bool { self.alive().is_some_and(|a| a.caller.contains(&loan)) }

    /// The one place just behind a point. (Behind a branching instruction
    /// there are several, each with its own point.)
    fn just_behind(&self, at: Point) -> Option<Spot> {
        match at {
            (_, Some(_)) => Some(at),
            (l, None) if l.statement_index < self.body[l.block].statements.len() => Some((l.successor_within_block(), None)),
            _ => None,
        }
    }
    /// Every variable and temporary that keeps this loan alive here.
    /// `rule`: by the rule rustc uses today, which knows one lifetime per
    /// variable for the whole function. It can keep a loan longer.
    pub(super) fn keepers(&self, loan: usize, spot: Spot, rule: bool) -> BTreeSet<Local> {
        if let Some(k) = self.memo.keepers.borrow().get(&(loan, spot, rule)) { return k.clone(); }
        let k = self.alive_through(loan, spot, rule);
        self.memo.keepers.borrow_mut().insert((loan, spot, rule), k.clone());
        k
    }
    fn alive_through(&self, loan: usize, spot: Spot, rule: bool) -> BTreeSet<Local> {
        let Some(a) = self.alive() else { return BTreeSet::new() };
        let (held, lives) = a.at(spot);
        let origins = a.out.origin_contains_loan_at.get(&held);
        let has = |r: &RegionVid| if rule { a.reach.get(loan).is_some_and(|x| x.contains(r)) } else { origins.is_some_and(|o| o.get(&(*r).into()).is_some_and(|ls| ls.contains(&rustc_borrowck::consumers::BorrowIndex::from_usize(loan)))) };
        let of = |vars: Option<&Vec<Local>>, regions: &BTreeMap<Local, Vec<RegionVid>>| -> Vec<Local> {
            vars.into_iter().flatten().copied().filter(|v| regions.get(v).is_some_and(|r| r.iter().any(has))).collect()
        };
        of(a.out.var_live_on_entry.get(&lives), &a.uses).into_iter().chain(of(a.out.var_drop_live_on_entry.get(&lives), &a.drops)).collect()
    }
    /// The loans that this variable, by its name, keeps alive here.
    pub(super) fn kept_by(&self, v: Local, spot: Spot) -> BTreeSet<usize> {
        let mut out = BTreeSet::new();
        let Some(a) = self.alive().filter(|_| self.facts.bindings.locals.contains_key(&v) && !self.hidden(v)) else { return out };
        let (held, lives) = a.at(spot);
        let Some(origins) = a.out.origin_contains_loan_at.get(&held) else { return out };
        for (live, regions) in [(&a.out.var_live_on_entry, &a.uses), (&a.out.var_drop_live_on_entry, &a.drops)] {
            if !live.get(&lives).is_some_and(|l| l.contains(&v)) { continue; }
            for r in regions.get(&v).into_iter().flatten() { out.extend(origins.get(&(*r).into()).into_iter().flatten().map(|l| l.as_usize())); }
        }
        out
    }
    /// The iterator of a `for` loop keeps one of these loans here.
    pub(super) fn loop_has(&self, loans: &[usize], spot: Spot) -> bool {
        loans.iter().any(|l| { let k = self.keepers(*l, spot, false); self.facts.iterators.iter().any(|i| k.contains(&i.storage)) })
    }
    /// Those with a name in the source.
    pub(super) fn named_keepers(&self, loan: usize, spot: Spot) -> BTreeSet<Local> {
        if let Some(k) = self.kept.borrow().get(&(loan, spot)) { return k.clone(); }
        let k: BTreeSet<Local> = self.keepers(loan, spot, false).into_iter().filter(|l| self.facts.bindings.locals.contains_key(l) && !self.hidden(*l)).collect();
        self.kept.borrow_mut().insert((loan, spot), k.clone());
        k
    }
    /// rustc still has this loan here: something that is read or dropped
    /// later needs it, or the caller does.
    pub(super) fn in_force(&self, loan: usize, spot: Spot) -> bool {
        !self.is_tracked(loan) || self.in_the_caller(loan) || !self.keepers(loan, spot, true).is_empty()
    }
    /// Who keeps an active loan alive by rustc's rule, if no value does.
    pub(super) fn rule_keepers(&self, loan: usize, spot: Spot) -> BTreeSet<Local> {
        if !self.keepers(loan, spot, false).is_empty() { return BTreeSet::new(); }
        self.keepers(loan, spot, true).into_iter().filter(|l| self.facts.bindings.locals.contains_key(l) && !self.hidden(*l)).collect()
    }
    /// The variable is read on this row of the source.
    pub(super) fn read_on(&self, v: Local, row: usize) -> bool {
        use crate::row_space::RowOf;
        self.touches(v, |reads, _| reads.iter().any(|r| { let s = self.body.source_info(*r).span.source_callsite(); self.tcx.row_of(s).0 == row }))
    }
    pub(super) fn touches<R>(&self, v: Local, ask: impl FnOnce(&[Location], &[Point]) -> R) -> R {
        let mut touched = self.touched.borrow_mut();
        let (reads, writes) = &*touched.entry(v).or_insert_with(|| {
            let mut t = Touches { of: v, reads: vec![], writes: vec![] };
            for b in self.mentions(v).iter().filter(|b| !self.body[**b].is_cleanup) { rustc_middle::mir::visit::Visitor::visit_basic_block_data(&mut t, *b, &self.body[*b]); }
            (t.reads, t.writes)
        });
        ask(reads, writes)
    }
    /// The variable's value is read again, on some way from here.
    pub(super) fn read_again(&self, v: Local, spot: Spot) -> bool {
        if let Some(is) = self.memo.again.borrow().get(&(v, spot)) { return *is; }
        let from = match spot { (l, None) => l, (_, Some(n)) => n.start_location() };
        // (`v = f(v)` reads it first.)
        let is = self.touches(v, |reads, writes| reads.iter().any(|r| self.slips(from, *r, &writes.iter().filter(|w| w.0 != *r).copied().collect::<Vec<_>>())));
        self.memo.again.borrow_mut().insert((v, spot), is);
        is
    }
    /// Those with a name, or else those rustc's rule has.
    fn keepers_by_any(&self, loan: usize, spot: Spot) -> BTreeSet<Local> {
        let now = self.named_keepers(loan, spot);
        if now.is_empty() { self.rule_keepers(loan, spot) } else { now }
    }
    /// Who keeps the loan last on a straight piece, if anybody does there.
    fn kept_along(&self, loan: usize, piece: usize) -> Rc<Option<BTreeSet<Local>>> {
        if let Some(k) = self.memo.along.borrow().get(&(loan, piece)) { return k.clone(); }
        let blocks = &self.pieces().blocks[piece];
        let last = (0..blocks.len()).rev().find_map(|i| {
            let end = self.body.terminator_loc(blocks[i]);
            let on = blocks.get(i + 1).map(|n| (end, Some(*n)));
            on.into_iter().chain((1..=end.statement_index).rev().map(|statement_index| (Location { statement_index, ..end }, None)))
                .map(|spot| { crate::work::work(crate::work::Work::Ways, 1); self.keepers_by_any(loan, spot) }).find(|k| !k.is_empty())
        });
        let last = Rc::new(last);
        self.memo.along.borrow_mut().insert((loan, piece), last.clone());
        last
    }
    /// The variables that keep the loan when it ends at this event.
    pub(super) fn last_keepers(&self, e: &Event<'_>, loan: usize, span: &Span) -> Option<BTreeSet<Local>> {
        let (at, gave_up) = (self.point(e.ev).0, self.gave_up.get());
        if let Some(k) = self.memo.last.borrow().get(&(loan, at, e.row)) { return k.clone(); }
        let pieces = self.pieces();
        let busy = span.ends.iter().chain([&span.made]).filter_map(|p| pieces.of[p.0.block]).map(|p| p.0).collect();
        // (Ways without the loan have nothing to end.)
        let told = self.ask(&Last { account: self, loan, span, busy }, (at, None), e.row)?;
        let all: BTreeSet<&BTreeSet<Local>> = told.any().into_iter().flatten().collect();
        let one = if all.len() == 1 { all.first().map(|x| (*x).clone()) } else { None };
        // (A question given up is asked again: each text that needs it says so.)
        if self.gave_up.get() == gave_up { self.memo.last.borrow_mut().insert((loan, at, e.row), one.clone()); }
        one
    }
    /// The variables that keep the loan first, over all ways on from the
    /// borrow, and where. The flag: some way ends it before any has it.
    pub(super) fn first_keepers(&self, loan: usize, span: &Span) -> (BTreeSet<Local>, Option<Spot>, bool) {
        let (mut out, mut place, mut without) = (BTreeSet::new(), None, false);
        let mut seen = BTreeSet::new();
        let mut work = vec![span.made];
        while let Some(p) = work.pop() {
            if !seen.insert(p) { continue; }
            if p != span.made && span.ends.contains(&p) { without = true; continue; }
            if let Some(s) = self.just_behind(p) {
                let k = self.named_keepers(loan, s);
                if !k.is_empty() { out.extend(k); place = place.or(Some(s)); continue; }
            }
            match p {
                (_, Some(n)) => work.push((n.start_location(), None)),
                (l, None) if l.statement_index < self.body[l.block].statements.len() => work.push((l.successor_within_block(), None)),
                (l, None) => {
                    let next = self.executable(l.block);
                    if next.is_empty() { without = true; }
                    work.extend(next.into_iter().map(|n| (l, Some(n))));
                }
            }
        }
        (out, place, without)
    }
    /// Has a temporary got its value here? (Its uses aren't events.)
    pub(super) fn made(&self, l: Local, at: Location, row: usize) -> Option<Told<bool>> {
        use rustc_middle::mir::{StatementKind, TerminatorKind};
        let mut span = Span { made: (at, None), ends: vec![] };
        let mut all = vec![];
        for (b, d) in self.mentions(l).iter().map(|b| (*b, &self.body[*b])).filter(|(_, d)| !d.is_cleanup) {
            for (i, s) in d.statements.iter().enumerate() {
                let p = (Location { block: b, statement_index: i }, None);
                match &s.kind { StatementKind::Assign(a) if a.0.local == l => all.push(p), StatementKind::StorageDead(x) if *x == l => span.ends.push(p), _ => {} }
            }
            if matches!(&d.terminator().kind, TerminatorKind::Call { destination, .. } if destination.local == l) { all.push((self.body.terminator_loc(b), None)); }
        }
        let of: Vec<Span> = all.into_iter().map(|made| Span { made, ends: span.ends.clone() }).collect();
        if of.is_empty() { return None; }
        self.lent(&of, (at, None), row)
    }
    /// The loan is alive somewhere on a later row.
    pub(super) fn alive_below(&self, span: &Span, row: usize) -> bool {
        self.points.iter().filter(|(r, _)| **r > row).flat_map(|(_, l)| l).any(|l| self.somewhere(std::slice::from_ref(span), (*l, None)))
    }
}
