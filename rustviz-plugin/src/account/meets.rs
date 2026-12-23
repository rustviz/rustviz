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
        let (Some(a), Some((row, _))) = (m.body.and_then(|b| accounts.get(&b)), m.rows) else { continue };
        // The pieces of its line that end here, and those that start here.
        let lines = |here: &dyn Fn(&Mark) -> bool| (0..marks.len()).filter(|&i| matches!(marks[i].kind, MarkKind::Line { .. }) && marks[i].body == m.body && marks[i].column() == m.column() && here(&marks[i])).collect::<Vec<_>>();
        let above = lines(&|l| l.rows.is_some_and(|r| r.1 == row));
        let below = lines(&|l| l.rows.is_some_and(|r| r.0 == row));
        let said = a.between(m, &above.iter().map(|&i| (&marks[i], &texts[i])).collect::<Vec<_>>(), &below.iter().map(|&i| (&marks[i], &texts[i])).collect::<Vec<_>>());
        if let Some(said) = said.filter(|_| texts[n].is_empty() || below.iter().any(|&i| shows(&marks[i]) == Some(Shows::CountedGone))) { texts[n] = said; }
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

    /// A `match`, `if let` or `let … else` on this row looks at the place.
    fn tested(&self, p: &PlaceId, row: usize) -> bool {
        use crate::row_space::RowOf;
        self.body.basic_blocks.iter().flat_map(|b| &b.statements).any(|s| matches!(&s.kind, StatementKind::FakeRead(f) if matches!(f.0, FakeReadCause::ForMatchedPlace(_)) && PlaceId::new(self.tcx, f.1).local == p.local)
            && self.tcx.row_of(s.source_info.span.source_callsite()).0 == row)
    }

    /// Whether a `?` is on this row.
    pub(super) fn tries_on(&self, row: usize) -> bool {
        use crate::row_space::RowOf;
        self.body.basic_blocks.iter().filter(|b| !b.is_cleanup).any(|b| matches!(b.terminator().kind, TerminatorKind::Call { .. })
            && b.terminator().source_info.span.is_desugaring(rustc_span::DesugaringKind::QuestionMark) && self.tcx.row_of(b.terminator().source_info.span.source_callsite()).0 == row)
    }

    /// The variable goes out of scope at this dot, though nothing is dropped:
    /// on every way, or on the one that ends here.
    pub(super) fn scope_ends(&self, m: &Mark) -> Option<Sentence> {
        let (column, row) = (m.column()?, m.rows?.0.0);
        let p = self.which(m, column)?;
        let what = self.column_as(p, self.told(column));
        let claim = if p.projection.is_empty() { Claim::OutOfScope { what, drops: Drops::Nothing } } else { Claim::PartOutOfScope { what, whole: self.column_as(&PlaceId::local(p.local), self.told(column).split('.').next()?) } };
        // (A `continue` or `return` leaves the scope; the other paths stay in it.)
        // Which path: by the test on this row, if it has one (a `?`).
        if !m.without.contains(&Without::PathEnds) { return Some(claim.into()); }
        let at: Vec<_> = m.path.on.iter().map(|c| match c.at { SegmentPoint::Before(l) | SegmentPoint::After(l) => (l, None), SegmentPoint::Edge { from, to } => (from, Some(to)) }).chain(m.events.iter().map(|e| (e.occurrence.exit.unwrap_or(e.occurrence.at), None))).collect();
        // (The line itself runs on this way only: nothing to add.)
        if self.whoever_comes(row, &at.iter().map(|a| (a.0, None)).collect::<Vec<_>>()) { return Some(claim.into()); }
        let named = at.into_iter().filter_map(|(l, to)| self.steps(l, to).into_iter().rev().find(|s| self.test_row(*s) == Some(row)).and_then(|s| self.name(s, row, l))).next();
        let (when, claim) = match named { Some(n) => (Some(Case(n)), claim), None => (None, Claim::May(Box::new(claim))) };
        Some(Sentence { when, claim })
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

    /// What a dot says that no event stands for.
    fn between(&self, m: &Mark, above: &[(&Mark, &Text)], below: &[(&Mark, &Text)]) -> Option<Text> {
        let column = m.column()?;
        let p = self.which(m, column)?;
        let row = m.rows?.0.0;
        let given = (1..=self.body.arg_count).contains(&p.local.as_usize());
        if m.without.contains(&Without::ParameterArrives) && given && !p.projection.is_empty() {
            return Some(vec![Claim::CameWith { caller: self.caller(), what: self.column_as(p, self.told(column)), whole: self.column_as(&PlaceId::local(p.local), self.told(column).split('.').next()?) }.into()]);
        }
        if m.without.contains(&Without::ScopeEnds) && !self.needs_drop(p) { return self.scope_ends(m).map(|s| vec![s]); }
        if !m.events.is_empty() { return None; }
        if m.without.contains(&Without::GuardReads) { return Some(vec![Claim::GuardReads { what: self.column_as(p, self.told(column)) }.into()]); }
        // Its line goes on, but nothing can use the value.
        let refused = |l: &[(&Mark, &Text)], s: Shows| l.iter().any(|(l, _)| l.state.is_some_and(|x| x.shows == s));
        if refused(below, Shows::CountedGone) && !refused(above, Shows::CountedGone) { return Some(vec![Claim::DeadCodeCounts { what: self.column_as(p, self.told(column)) }.into()]); }
        if refused(below, Shows::Refused) && !refused(above, Shows::Refused) {
            let because = below.iter().find(|(l, _)| l.state.is_some_and(|x| x.shows == Shows::Refused)).map_or(&[][..], |(l, _)| &l.because);
            return self.broken_by(because, p, self.told(column), row).or_else(|| self.barred(p, self.told(column), row, true)).map(|c| vec![c.into()]);
        }
        if below.iter().any(|(_, t)| t.iter().any(|s| matches!(s.claim, Claim::NotInScope { .. }))) {
            return self.completed(self.facts.column(p)?, row).map(|c| vec![c.into()]);
        }
        // (Another path's line may go on past this row.)
        let ends = below.is_empty() || !m.path.on.is_empty() && !m.path.on.iter().any(|c| c.row == row);
        if ends && (m.without.contains(&Without::NeverReturns) || self.never_goes_on(m, row)) { return Some(vec![Claim::PathEnds.into()]); }
        // (The storage of a parameter ends with the function, not at a statement.
        // Its line can end before that, where nothing needs it any more.)
        let last = { use crate::row_space::RowOf; self.tcx.end_row_of(self.body.span.source_callsite()).0 };
        if ends && given && row == last || m.without.contains(&Without::PathEnds) && !self.needs_drop(p) {
            let what = self.column_as(p, self.told(column));
            let whole = self.column_as(&PlaceId::local(p.local), self.told(column).split('.').next()?);
            return Some(if p.projection.is_empty() { vec![Claim::OutOfScope { what, drops: Drops::Nothing }.into()] }
                else if p.projection.contains(&EndProjection::Deref) { vec![Claim::OnlyThisEnds { what: whole }.into(), Claim::BelongsTo { what, whole: None }.into()] }
                else { vec![Claim::PartOutOfScope { what, whole }.into()] });
        }
        let one = if let [(_, t)] = below { Some(*t) } else { None };
        let junction = self.junction(m, one).unwrap_or_default();
        if !junction.is_empty() { return Some(junction); }
        if m.without.contains(&Without::Tested) || self.tested(p, row) || self.looks_at(&self.tests_on(row), p) { return Some(vec![Claim::Tested { what: self.column_as(p, self.told(column)) }.into()]); }
        // The value isn't needed on the way on, or its scope ends there.
        if ends {
            let end = self.line_ends(m, p, self.told(column));
            if end.is_some() || below.is_empty() { return end; }
        }
        let plain = |t: &Text| t.iter().map(|s| Sentence { when: s.when.clone(), claim: s.claim.clone() }).collect::<Text>();
        // Paths that meet or part and show the same: nothing differs for the value.
        let shown = |l: &Mark| l.state.map(|s| s.shows);
        let other = |l: &Mark| above.iter().any(|(a, _)| shown(a) != shown(l));
        if above.len() + below.len() > 2 && !below.iter().any(|(l, _)| other(l)) { return Some(vec![if above.len() > 1 { Claim::PathsMeet } else { Claim::PathsPart }.into()]); }
        if below.len() > 1 {
            // (Borrowed so far, and free on one of the ways on; or gone on one of them.)
            let was = above.iter().find_map(|(l, _)| match shown(l) { Some(Shows::Lent) => Some(How::Mutable), Some(Shows::ReadOnly) => Some(How::Shared), _ => None });
            let free = below.iter().any(|(l, _)| shown(l) == Some(Shows::All));
            let ends = was.filter(|_| free).map(|how| Claim::MayEnd { how, of: vec![self.column_as(p, self.told(column))] }.into());
// (What the line of one of the ways says, as something that may be.)
            let may = |c: &Claim| match c {
                Claim::MayLack { .. } => Some(c.clone()),
                Claim::MovedOut { what, line } => Some(Claim::MayLack { what: what.clone(), ways: vec![super::claim::Lacks::MovedOut { line: *line }], surely: false }),
                Claim::PartsMovedOut { parts, whole } => Some(Claim::MayLack { what: whole.clone(), ways: vec![super::claim::Lacks::Parts(parts.clone(), vec![])], surely: false }),
                Claim::NoValue { what, .. } | Claim::CantUse { what, .. } => Some(Claim::MayLack { what: what.clone(), ways: vec![super::claim::Lacks::Value], surely: false }),
                Claim::Borrowed { what, how, by, more, reads, .. } => Some(Claim::Borrowed { what: what.clone(), how: *how, sure: super::claim::Sure::MayStill, by: by.clone(), more: more.clone(), reads: *reads }),
                _ => None,
            };
            let gone = below.iter().filter(|(l, _)| other(l)).flat_map(|(_, t)| t.iter()).find_map(|s| may(&s.claim)).map(Sentence::from);
            let said: Text = ends.or(gone).into_iter().collect();
            return Some(std::iter::once(Claim::PathsPart.into()).chain(said).collect());
        }
        // Its line says something else from here on.
        let [(_, now)] = below else { return None };
        // (Which rows its line goes by isn't what changes here.)
        let now = &plain(now).into_iter().filter(|s| !matches!(s.claim, Claim::OtherPathBeside)).collect::<Text>();
        if now.is_empty() { return if above.len() > 1 { Some(vec![Claim::PathsMeet.into()]) } else { None }; }
        if above.is_empty() { return Some(plain(now)); }
        if above.iter().all(|(_, t)| *t == now) { return None; }
        // (Where a borrow is over, that is what changes, not that paths meet.)
        let back = below.iter().any(|(l, _)| shown(l) == Some(Shows::All)) && above.iter().any(|(l, _)| matches!(shown(l), Some(Shows::Lent | Shows::ReadOnly)));
        if back { return Some(vec![Claim::NotBorrowedAfter { of: vec![self.in_words(p, self.told(column))] }.into()]); }
        if above.len() > 1 { return Some(std::iter::once(Claim::PathsMeet.into()).chain(plain(now)).collect()); }
        let line = self.line(row)?;
        let mut claims = plain(now).into_iter();
        let first = claims.next()?;
        Some(std::iter::once(Sentence { when: None, claim: Claim::FromLine { line, claim: Box::new(first.claim) } }).chain(claims).collect())
    }

    /// No way from this row comes back to the caller (`panic!`, `exit`, `loop {}`).
    fn never_goes_on(&self, m: &Mark, row: usize) -> bool {
        // (A macro's own statements belong to no row: where the lines into the dot end.)
        let own = self.points.get(&row).filter(|all| !all.is_empty()).cloned();
        let from = own.unwrap_or_else(|| m.path.on.iter().map(|c| match c.at { SegmentPoint::Before(l) | SegmentPoint::After(l) => l, SegmentPoint::Edge { to, .. } => to }).collect());
        !from.is_empty() && from.iter().all(|l| self.no_way_back(*l))
    }

    /// Nothing from here on comes back to the caller.
    pub(super) fn no_way_back(&self, from: Location) -> bool {
        !self.reached(from, &[]).iter().any(|r| matches!(self.body[r.block].terminator().kind, TerminatorKind::Return | TerminatorKind::TailCall { .. }) && *r == self.body.terminator_loc(r.block))
    }

    /// `below`: what the one line below the dot says. It holds from here on, so the
    /// dot says it too and asks nothing again.
    fn junction(&self, m: &Mark, below: Option<&Text>) -> Option<Text> {
        let p = self.which(m, m.column()?)?;
        let name = Name::of(p, self.told(m.column()?));
        let (row, end) = m.rows.map(|(a, b)| (a.0, b.0 + 1))?;
        // (Where the lines below the dot start. Without one there is no way on.)
        let on: Vec<Location> = m.path.on.iter().filter(|c| c.row == row).filter_map(|Cut { at, .. }| match *at {
            SegmentPoint::Before(l) => Some(l), SegmentPoint::Edge { to, .. } => Some(to), SegmentPoint::After(l) => self.next_of((l, None)).first().copied(),
        }).collect();
        let on = if on.is_empty() { self.together(m).into_iter().collect() } else { on };
        let dom = self.body.basic_blocks.dominators();
        let first = on.iter().map(|l| l.block).reduce(|a, b| {
            let mut a = a;
            while !dom.dominates(a, b) { let Some(up) = dom.immediate_dominator(a) else { break }; a = up; }
            a
        })?;
        let mut text = self.where_paths_meet(first, &on, p, name.text.as_str(), row, end).and(below).filter(|t| !t.is_empty()).map_or(vec![], |t| std::iter::once(Claim::PathsMeet.into()).chain(t.iter().cloned()).collect());
        let parts = self.where_paths_part(p, row);
        if !parts.is_empty() { text.push(Claim::PathsPart.into()); text.extend(parts); }
        Some(text)
    }

    /// Where a line ends although nothing happens to the value.
    fn line_ends(&self, m: &Mark, p: &PlaceId, name: &str) -> Option<Text> {
        let what = self.column_as(p, name);
        let from: Vec<Location> = m.path.on.iter().map(|c| match c.at { SegmentPoint::Before(l) | SegmentPoint::After(l) => l, SegmentPoint::Edge { to, .. } => to }).collect();
        if from.is_empty() { return None; }
        let dead = |l: &Location| self.body[l.block].statements.get(l.statement_index).is_some_and(|s| matches!(s.kind, StatementKind::StorageDead(d) if d == p.local));
        let ends: Vec<Location> = self.mentions(p.local).iter().copied().flat_map(|b| (0..self.body[b].statements.len()).map(move |i| Location { block: b, statement_index: i })).filter(dead).collect();
        let on: BTreeSet<Location> = from.iter().flat_map(|l| self.reached(*l, &ends)).collect();
        if self.events.iter().any(|e| on.contains(&e.ev.occurrence.at) && !from.contains(&e.ev.occurrence.at) && !ends.contains(&e.ev.occurrence.at) && self.next(e, p).is_some()) { return None; }
        let row = m.rows?.0.0;
        let here = { use crate::row_space::RowOf; ends.iter().any(|l| on.contains(l) && self.tcx.end_row_of(self.body.source_info(*l).span.source_callsite()).0 == row) };
        Some(vec![if !here { Claim::NotUsedAnyMore { what, anew: false } } else if p.projection.is_empty() { Claim::OutOfScope { what, drops: Drops::Nothing } }
            else { Claim::PartOutOfScope { what, whole: self.column_as(&PlaceId::local(p.local), name.split('.').next()?) } }.into()])
    }

    /// The tests on this row, in the order they run.
    fn tests_on(&self, row: usize) -> Vec<BasicBlock> {
        let dom = self.body.basic_blocks.dominators();
        let mut all: Vec<BasicBlock> = self.facts.switches.iter().filter(|s| self.test_row(Step::Test(s.edge.switch.block, s.edge.successor)) == Some(row)).map(|s| s.edge.switch.block)
            .filter(|b| !self.facts.dead_blocks.contains(b) && graph::executable(self.body, *b).len() > 1).collect();
        all.sort_by(|a, b| if a == b { std::cmp::Ordering::Equal } else if dom.dominates(*a, *b) { std::cmp::Ordering::Less } else if dom.dominates(*b, *a) { std::cmp::Ordering::Greater } else { a.cmp(b) });
        all.dedup();
        all
    }

    /// Where the ways go on behind all tests of the row (`a && b` are two).
    fn ways_behind(&self, tests: &[BasicBlock]) -> Vec<Location> {
        let dom = self.body.basic_blocks.dominators();
        let mut out: Vec<Location> = tests.iter().flat_map(|t| graph::executable(self.body, *t)).filter(|n| !tests.iter().any(|t| dom.dominates(*n, *t))).map(|n| n.start_location()).collect();
        out.sort(); out.dedup();
        out
    }

    /// One of these tests looks at the place.
    fn looks_at(&self, tests: &[BasicBlock], p: &PlaceId) -> bool {
        let of = |q: rustc_middle::mir::Place<'_>| PlaceId::new(self.tcx, rustc_middle::mir::Place { local: q.local, projection: rustc_middle::ty::List::empty() }).local == p.local;
        tests.iter().any(|b| self.body[*b].statements.iter().any(|s| matches!(&s.kind, StatementKind::Assign(a) if matches!(&a.1, Rvalue::Discriminant(q) if of(*q))))
            || matches!(&self.body[*b].terminator().kind, TerminatorKind::SwitchInt { discr, .. } if discr.place().is_some_and(of)))
    }

    /// Where the paths that end at a dot come together, if none goes on.
    fn together(&self, m: &Mark) -> Option<Location> {
        let ways: Vec<BTreeSet<Location>> = m.path.on.iter().map(|c| {
            let l = match c.at { SegmentPoint::Before(l) | SegmentPoint::After(l) => l, SegmentPoint::Edge { to, .. } => to };
            self.reached(l, &[])
        }).collect();
        let shared: BTreeSet<Location> = ways.iter().skip(1).fold(ways.first()?.clone(), |a, b| a.intersection(b).copied().collect());
        shared.iter().copied().find(|l| l.statement_index == 0 && self.preds(l.block).iter().any(|b| !shared.contains(&self.body.terminator_loc(*b))))
    }

    /// What holds behind the dot, if the paths into it differ in that.
    fn where_paths_meet(&self, first: BasicBlock, on: &[Location], p: &PlaceId, name: &str, row: usize, end: usize) -> Option<Vec<Claim>> {
        let into = self.meeting(first, on, row)?;
        let at = |spot: Spot| self.state(Default::default(), p, name, row, Some(spot), end);
        let mut ways = self.preds(into).into_iter().map(|b| at((self.body.terminator_loc(b), Some(into))));
        let one = ways.next()?;
        if ways.all(|w| w == one) { return None; }
        at((into.start_location(), None))
    }

    /// The block several paths enter, with no other row's code between it and
    /// the dot.
    fn meeting(&self, mut b: BasicBlock, on: &[Location], row: usize) -> Option<BasicBlock> {
        let mut to = on.iter().filter(|l| l.block == b).map(|l| l.statement_index).min().unwrap_or(self.body[b].statements.len());
        loop {
            if self.points.iter().any(|(r, all)| *r != row && all.iter().any(|l| l.block == b && l.statement_index < to)) { return None; }
            match self.preds(b)[..] { [one] => { b = one; to = self.body[one].statements.len(); } [] => return None, _ => return Some(b) }
        }
    }

    /// What happens to the variable next on each of the ways behind this
    /// row's tests, until they are together again: one thing for each way.
    fn where_paths_part(&self, p: &PlaceId, row: usize) -> Text {
        let tests = self.tests_on(row);
        let Some(first) = tests.first() else { return vec![] };
        let on = self.ways_behind(&tests);
        let given = self.steps(self.body.terminator_loc(*first), None);
        // (Not over the first test again: in a loop every way comes back to it.)
        let again = [self.body.terminator_loc(*first)];
        let reached: Vec<BTreeSet<Location>> = on.iter().map(|l| self.reached(*l, &again)).collect();
        let shared: BTreeSet<Location> = reached.iter().skip(1).fold(reached.first().cloned().unwrap_or_default(), |a, b| a.intersection(b).copied().collect());
        // (A row above comes only on the next pass of a loop.)
        let touches: Vec<(&Event<'_>, Next)> = self.events.iter().filter(|e| e.row > row || tests.iter().any(|t| self.body.basic_blocks.dominators().dominates(*t, e.ev.occurrence.at.block)))
            .filter_map(|e| Some((e, self.next(e, p)?)))
            // (A loop's variable is a new one on the next pass.)
            .filter(|(e, does)| !(*does == Next::Gets && e.row <= row && matches!(e.ev.fact, Fact::Init { reassign: false, .. }))).collect();
        let stops: Vec<Location> = touches.iter().map(|(e, _)| e.ev.occurrence.at).chain(shared.iter().copied()).collect();
        let mut found: BTreeMap<(usize, Next), (Vec<Location>, Vec<&Event<'_>>)> = BTreeMap::new();
        for from in on.iter().filter(|l| !shared.contains(*l)) {
            let near = self.reached(*from, &stops);
            for &(e, next) in touches.iter().filter(|(e, _)| near.contains(&e.ev.occurrence.at) && !shared.contains(&e.ev.occurrence.at)) {
                let (ways, all) = found.entry((e.row, next)).or_default();
                if !ways.contains(from) { ways.push(*from); }
                if !all.iter().any(|x| std::ptr::eq(*x, e)) { all.push(e); }
            }
        }
        let mut out: Vec<(bool, Next, Sentence)> = vec![];
        for ((r, does), (from, events)) in found {
            // (Certain is what every run of the ways it names comes to.)
            let points: Vec<super::paths::Point> = events.iter().map(|e| self.point(e.ev)).collect();
            let sure = from.iter().all(|f| self.reaches_always(*f, &points));
            let mut names: Vec<Option<Case>> = from.iter().map(|f| self.way_name(*f, &given, row)).collect();
            names.dedup();
            // (A way without a name: then the others must not stand there alone.)
            let [Some(when)] = &names[..] else { return vec![] };
            if past(&when.0) { return vec![]; }
            let when = when.clone();
            let (e, Some(l)) = (events[0], self.line(r)) else { continue };
            let Some(q) = e.ev.place.as_ref() else { continue };
            // (Of the whole value only what the column shows of it.)
            let what = self.named(if q.contains(p) { p } else { q }, e.ev.occurrence.at);
            let line = Some(l).filter(|l| !when.clause().ends_with(&format!(" on L{l}")));
            let new = (!sure, does, Sentence { when: Some(when), claim: Claim::Next { what, does, line, sure } });
            // The surest, and of these what matters most to the value.
            match out.iter_mut().find(|o| o.2.when == new.2.when) { Some(o) => if (new.0, new.1) < (o.0, o.1) { *o = new; }, None => out.push(new) }
        }
        out.into_iter().map(|o| o.2).collect()
    }

    /// All that this way has passed on this row: the whole condition, not its
    /// first test (`a && b`).
    fn way_name(&self, from: Location, given: &[Step], row: usize) -> Option<Case> {
        let steps: Vec<Step> = self.steps(from, None).into_iter().filter(|s| !given.contains(s)).collect();
        if let Some(s) = steps.iter().rev().find(|s| matches!(s, Step::Arm(_)) && self.test_row(**s) == Some(row)) { return self.name(*s, row, from).map(Case); }
        let names: Vec<String> = steps.iter().map(|s| self.name(*s, row, from)).collect::<Option<_>>()?;
        let (first, rest) = names.split_first()?;
        if !rest.is_empty() && !names.iter().all(|n| n.starts_with("When ")) { return None; }
        Some(Case(rest.iter().fold(first.clone(), |all, n| format!("{} and {}", all.trim_end_matches(", "), &n["When ".len()..]))))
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
