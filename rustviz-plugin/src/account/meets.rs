//! A dot at which nothing happens to the variable, but its line changes: the
//! paths meet or part there, or the line starts, ends or shows something else
//! from there on. The dot says what differs. If nothing does it stays silent.
use super::claim::{Claim, Drops, How, Name, Next, Sentence, Text};
use super::paths::Step;
use super::ways::{Case, Spot};
use super::*;
use crate::facts::marks::{Cut, Mark, MarkKind, Shows, Without};
use crate::facts::{graph, EndProjection, Fact, FactBorrowKind, SegmentPoint};
use rustc_middle::mir::{BasicBlock, FakeReadCause, Rvalue, StatementKind, TerminatorKind};
use std::collections::BTreeSet;

pub(super) fn tell(accounts: &BTreeMap<u32, Account<'_, '_>>, marks: &[Mark], texts: &mut [Text]) {
    let shows = |m: &Mark| m.state.map(|s| s.shows);
    // A line rustc refuses any use of: why.
    for (m, text) in marks.iter().zip(&mut *texts).filter(|(m, _)| matches!(shows(m), Some(Shows::Refused | Shows::CountedGone))) {
        let (Some(a), Some((row, _)), Some(c)) = (m.body.and_then(|b| accounts.get(&b)), m.rows, m.column()) else { continue };
        let Some(p) = a.which(m, c) else { continue };
        // (Its first row: where the refusal begins.)
        let same = |l: &&Mark| shows(l) == shows(m) && l.body == m.body && l.column() == m.column();
        let mut from = row.0;
        while let Some(up) = marks.iter().filter(same).filter_map(|l| l.rows).find(|r| r.1.0 == from && r.0.0 < from) { from = up.0.0; }
        if text.iter().any(|s| matches!(s.claim, Claim::CantUse { .. } | Claim::DeadCodeCounts { .. })) { continue; }
        if shows(m) == Some(Shows::CountedGone) { *text = vec![Claim::DeadCodeCounts { what: a.column_as(p, a.told(c)) }.into()]; }
        else if let Some(b) = a.broken_by(&m.because, p, a.told(c), usize::MAX).or_else(|| a.barred(p, a.told(c), from, false)) { *text = vec![b.into()]; }
    }
    // A piece that stands only for code that never runs.
    for (m, text) in marks.iter().zip(&mut *texts).filter(|(m, t)| t.is_empty() && matches!(m.kind, MarkKind::Line { .. } | MarkKind::Dot)) {
        let Some(a) = m.body.and_then(|b| accounts.get(&b)) else { continue };
        let mut at = m.path.from.iter().chain(m.path.on.iter()).map(|c| match c.at { SegmentPoint::Before(l) | SegmentPoint::After(l) => l, SegmentPoint::Edge { to, .. } => to }).peekable();
        let dead_row = m.rows.is_some_and(|r| a.facts.dead_lines.contains(&r.0.0));
        if dead_row || at.peek().is_some() && at.all(|l| a.facts.dead_blocks.contains(&l.block)) { *text = vec![Claim::WayNeverRuns.into()]; }
    }
    for (m, text) in marks.iter().zip(&mut *texts).filter(|(m, t)| m.kind == MarkKind::Header && t.is_empty()) {
        if let Some(name) = m.column().and_then(|c| a_static(accounts, m, &c.label, c.places.is_empty())) { *text = super::page::of_a_static(accounts.values().next().unwrap().tcx, name); }
    }
    let open = |t: &Text| t.is_empty() || matches!(&t[..], [s] if s.claim == Claim::NeverRuns);
    for n in (0..marks.len()).filter(|&n| marks[n].kind == MarkKind::Dot && open(&texts[n])).collect::<Vec<_>>() {
        let m = &marks[n];
        if let Some(name) = m.column().and_then(|c| a_static(accounts, m, &c.label, c.places.is_empty())) { texts[n] = super::page::of_a_static(accounts.values().next().unwrap().tcx, name); continue; }
        let (Some(a), Some((row, _)), Some(_)) = (m.body.and_then(|b| accounts.get(&b)), m.rows, m.column()) else { continue };
        // The pieces of its line that end here, and those that start here.
        let lines = |here: &dyn Fn(&Mark) -> bool| (0..marks.len()).filter(|&i| matches!(marks[i].kind, MarkKind::Line { .. }) && marks[i].body == m.body && marks[i].column() == m.column() && here(&marks[i])).collect::<Vec<_>>();
        let above = lines(&|l| l.rows.is_some_and(|r| r.1 == row));
        let below = lines(&|l| l.rows.is_some_and(|r| r.0 == row));
        let said = a.quiet_text(m, m.column().unwrap(), &above.iter().map(|&i| (&marks[i], &texts[i])).collect::<Vec<_>>(), &below.iter().map(|&i| (&marks[i], &texts[i])).collect::<Vec<_>>());
        if super::why() && said.is_empty() && texts[n].is_empty() {
            let of = |l: &Vec<usize>| l.iter().map(|&i| (marks[i].state.map(|s| (s.shows, s.waits)), super::claim::print(&texts[i]))).collect::<Vec<_>>();
            eprintln!("ACCOUNT quiet {} {row:?} {:?} above {:?} below {:?}", m.column().map_or("", |c| c.label.as_str()), m.without, of(&above), of(&below));
        }
        if texts[n].is_empty() || below.iter().any(|&i| shows(&marks[i]) == Some(Shows::CountedGone)) { texts[n] = said; }
    }
}

/// It names a test further up whose ways have met again: no name for a way here.
pub(super) fn past(when: &str) -> bool {
    when.ends_with(" ran, ") || when.starts_with("When ") && when.trim_end_matches(", ").rsplit_once(" on L").is_some_and(|(_, l)| l.split(' ').next().is_some_and(|l| l.bytes().all(|b| b.is_ascii_digit())))
        || when.starts_with("When the condition on L") || when.starts_with("When the if let on L") || when.starts_with("When the loop on L")
}

/// The column shows a static: on its own declaration, or in a function.
fn a_static<'m>(accounts: &BTreeMap<u32, Account<'_, '_>>, m: &Mark, label: &'m str, nowhere: bool) -> Option<&'m str> {
    let tcx = accounts.values().next()?.tcx;
    // (`f::EMPTY`, where several functions have one of that name.)
    let own_name = label.rsplit("::").next()?;
    let is = |d: rustc_hir::def_id::DefId| matches!(tcx.def_kind(d), rustc_hir::def::DefKind::Static { .. });
    let own = m.body.and_then(|b| accounts.get(&b)).is_some_and(|a| is(a.facts.def_id));
    (own || nowhere && tcx.hir_crate_items(()).definitions().any(|d| is(d.to_def_id()) && tcx.item_name(d.to_def_id()).as_str() == own_name)).then_some(own_name)
}

impl Account<'_, '_> {
    /// What broke the loans its value would need, as the mark has it: the first
    /// thing done to what it borrows before this row's end.
    pub(super) fn broken_by(&self, because: &[crate::facts::marks::Because], p: &PlaceId, name: &str, row: usize) -> Option<Claim> {
        if std::env::var_os("RV3_ACCOUNT_WHY").is_some() { for b in because { eprintln!("ACCOUNT broken {name} {row} {b:?} lender {:?} there {:?}", self.loan(b.loan).map(|l| (&l.lender_place, l.source)), self.events.iter().filter(|e| Some(e.ev.occurrence.at) == b.against).map(|e| (e.row, &e.ev.place)).collect::<Vec<_>>()); } }
        let done = because.iter().filter_map(|b| {
            let l = self.loan(b.loan)?;
            let (of, by) = (l.lender_place.as_ref()?, b.against?);
            let near = |e: &&Event<'_>| e.ev.occurrence.at == by && !matches!(e.ev.fact, Fact::BorrowEnd { .. } | Fact::HoldEnd { .. }) && e.ev.place.as_ref().is_some_and(|x| of.contains(x) || x.contains(of));
            let row = self.events.iter().find(near).map_or_else(|| self.row_at(by), |e| e.row);
            Some((row, l, self.events.iter().filter(near).find_map(|e| self.next(e, of)).unwrap_or_else(|| self.does_at(by))))
        });
        let (at, l, does) = done.min_by_key(|d| d.0)?;
        let lender = self.named(l.lender_place.as_ref()?, l.issue?);
        let how = if l.kind == FactBorrowKind::Shared { How::Shared } else { How::Mutable };
        Some(Claim::Barred { what: self.column_as(p, name), how, lender, does, line: if at == row { None } else { Some(self.line(at)?) } })
    }
    /// What one instruction does to the place it is about, by itself.
    fn does_at(&self, at: Location) -> Next {
        use rustc_middle::mir::BorrowKind;
        match self.body[at.block].statements.get(at.statement_index).map(|s| &s.kind) {
            Some(StatementKind::Assign(a)) => match &a.1 { Rvalue::Ref(_, k, _) => Next::Borrowed { mutably: matches!(k, BorrowKind::Mut { .. }) }, _ => Next::Read },
            Some(StatementKind::StorageDead(_)) => Next::Dropped,
            Some(_) => Next::Read,
            None => match self.body[at.block].terminator().kind { TerminatorKind::Drop { .. } => Next::Dropped, TerminatorKind::Call { .. } => Next::Gets, _ => Next::Read },
        }
    }
    /// The use of what this variable borrows that ends all use of it: on this
    /// row (`here`), or the last one before it.
    fn barred(&self, p: &PlaceId, name: &str, row: usize, here: bool) -> Option<Claim> {
        let had: BTreeSet<usize> = self.events_of(p.local).filter(|e| matches!(e.ev.fact, Fact::Init { .. }))
            .flat_map(|e| self.next_of(self.point(e.ev))).flat_map(|l| self.kept_by(p.local, (l, None))).collect();
        let lent: Vec<&crate::facts::LoanInfo> = self.facts.loans.iter().filter(|l| l.lender_place.as_ref().is_some_and(|q| q.local != p.local) && self.copied(l).is_none())
            .filter(|l| l.direct_holders.iter().any(|h| h.local == p.local) || had.contains(&l.loan)).collect();
        let acts = self.events.iter().filter(|e| if here { e.row == row } else { e.row <= row }).filter_map(|e| {
            let l = lent.iter().find(|l| l.issue != Some(e.ev.occurrence.at) && l.lender_place.as_ref().is_some_and(|q| e.ev.place.as_ref().is_some_and(|x| q.contains(x) || x.contains(q))))?;
            let does = self.next(e, l.lender_place.as_ref()?)?;
            // (Reading what is only read is no use against the borrow.)
            let against = l.kind != FactBorrowKind::Shared || matches!(does, Next::Moves | Next::Gets | Next::Dropped | Next::Borrowed { mutably: true });
            against.then_some((e, *l, does))
        });
        let (e, l, does) = acts.max_by_key(|(e, ..)| e.row)?;
        let lender = self.named(l.lender_place.as_ref()?, l.issue.unwrap_or(e.ev.occurrence.at));
        let how = if l.kind == FactBorrowKind::Shared { How::Shared } else { How::Mutable };
        Some(Claim::Barred { what: self.column_as(p, name), how, lender, does, line: if here { None } else { Some(self.line(e.row)?) } })
    }


    /// Whether a `?` is on this row.
    pub(super) fn tries_on(&self, row: usize) -> bool {
        use crate::row_space::RowOf;
        self.body.basic_blocks.iter().filter(|b| !b.is_cleanup).any(|b| matches!(b.terminator().kind, TerminatorKind::Call { .. })
            && b.terminator().source_info.span.is_desugaring(rustc_span::DesugaringKind::QuestionMark) && self.tcx.row_of(b.terminator().source_info.span.source_callsite()).0 == row)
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

    /// Nothing from here on comes back to the caller.
    pub(super) fn no_way_back(&self, from: Location) -> bool {
        !self.reached(from, &[]).iter().any(|r| matches!(self.body[r.block].terminator().kind, TerminatorKind::Return | TerminatorKind::TailCall { .. }) && *r == self.body.terminator_loc(r.block))
    }











    /// All that can run from here on, up to these.
    fn reached(&self, from: Location, stops: &[Location]) -> BTreeSet<Location> {
        let (mut seen, mut work) = (BTreeSet::new(), vec![from]);
        while let Some(l) = work.pop() {
            if !seen.insert(l) || stops.contains(&l) { continue; }
            if l.statement_index < self.body[l.block].statements.len() { work.push(l.successor_within_block()); }
            else { work.extend(graph::executable(self.body, l.block).into_iter().map(|b| b.start_location())); }
        }
        seen
    }

    pub(super) fn next(&self, e: &Event<'_>, p: &PlaceId) -> Option<Next> {
        let q = e.ev.place.as_ref()?;
        if !(q.contains(p) || p.contains(q)) { return None; }
        Some(match &e.ev.fact {
            Fact::Move { .. } => Next::Moves,
            Fact::Init { .. } => Next::Gets,
            Fact::Borrow { loan, .. } => Next::Borrowed { mutably: self.loan(*loan).is_some_and(|l| l.kind != FactBorrowKind::Shared) },
            Fact::Copy { .. } => Next::Read,
            Fact::Drop { at_reassign: false, .. } => Next::Dropped,
            _ => return None,
        })
    }
}
