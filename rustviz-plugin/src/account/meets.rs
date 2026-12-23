//! A dot at which nothing happens to the variable, but its line changes: the
//! paths meet or part there, or the line starts, ends or shows something else
//! from there on. The dot says what differs. If nothing does it stays silent.
use super::claim::{Claim, Drops, Name, Next, Sentence, Text};
use super::paths::Step;
use super::ways::{Case, Spot};
use super::*;
use crate::facts::marks::{Cut, Mark, MarkKind, Without};
use crate::facts::{graph, EndProjection, Fact, FactBorrowKind, SegmentPoint};
use rustc_middle::mir::{BasicBlock, TerminatorKind};
use std::collections::BTreeSet;

pub(super) fn tell(accounts: &BTreeMap<u32, Account<'_, '_>>, marks: &[Mark], texts: &mut [Text]) {
    for n in (0..marks.len()).filter(|&n| marks[n].kind == MarkKind::Dot && texts[n].is_empty()).collect::<Vec<_>>() {
        let m = &marks[n];
        let (Some(a), Some((row, _))) = (m.body.and_then(|b| accounts.get(&b)), m.rows) else { continue };
        // The pieces of its line that end here, and those that start here.
        let lines = |here: &dyn Fn(&Mark) -> bool| (0..marks.len()).filter(|&i| matches!(marks[i].kind, MarkKind::Line { .. }) && marks[i].body == m.body && marks[i].column() == m.column() && here(&marks[i])).collect::<Vec<_>>();
        let above = lines(&|l| l.rows.is_some_and(|r| r.1 == row));
        let below = lines(&|l| l.rows.is_some_and(|r| r.0 == row));
        texts[n] = a.between(m, &above.iter().map(|&i| (&marks[i], &texts[i])).collect::<Vec<_>>(), &below.iter().map(|&i| (&marks[i], &texts[i])).collect::<Vec<_>>()).unwrap_or_default();
    }
}

impl Account<'_, '_> {
    /// What a dot says that no event stands for.
    fn between(&self, m: &Mark, above: &[(&Mark, &Text)], below: &[(&Mark, &Text)]) -> Option<Text> {
        let column = m.column()?;
        let p = column.places.first()?;
        let row = m.rows?.0.0;
        let given = (1..=self.body.arg_count).contains(&p.local.as_usize());
        if m.without.contains(&Without::ParameterArrives) && given && !p.projection.is_empty() {
            return Some(vec![Claim::CameWith { what: self.column_as(p, self.told(column)), whole: self.column_as(&PlaceId::local(p.local), self.told(column).split('.').next()?) }.into()]);
        }
        if m.without.contains(&Without::ScopeEnds) && !self.needs_drop(p) {
            let what = self.column_as(p, self.told(column));
            return Some(vec![if p.projection.is_empty() { Claim::OutOfScope { what, drops: Drops::Nothing } } else { Claim::PartOutOfScope { what, whole: self.column_as(&PlaceId::local(p.local), self.told(column).split('.').next()?) } }.into()]);
        }
        if !m.events.is_empty() { return None; }
        if below.iter().any(|(_, t)| t.iter().any(|s| matches!(s.claim, Claim::NotInScope { .. }))) {
            return self.completed(self.facts.column(p)?, row).map(|c| vec![c.into()]);
        }
        if below.is_empty() && self.never_goes_on(m, row) { return Some(vec![Claim::PathEnds.into()]); }
        // (The storage of a parameter ends with the function, not at a statement.)
        if below.is_empty() && given && row == self.last_row() {
            let what = self.column_as(p, self.told(column));
            let whole = self.column_as(&PlaceId::local(p.local), self.told(column).split('.').next()?);
            return Some(if p.projection.is_empty() { vec![Claim::OutOfScope { what, drops: Drops::Nothing }.into()] }
                else if p.projection.contains(&EndProjection::Deref) { vec![Claim::OnlyThisEnds { what: whole }.into(), Claim::BelongsTo { what, whole: None }.into()] }
                else { vec![Claim::PartOutOfScope { what, whole }.into()] });
        }
        let junction = self.junction(m).unwrap_or_default();
        if !junction.is_empty() { return Some(junction); }
        // Its line says something else from here on.
        let [(_, now)] = below else { return None };
        if above.is_empty() { return Some(now.iter().map(|s| Sentence { when: s.when.clone(), claim: s.claim.clone() }).collect()); }
        if above.iter().all(|(_, t)| t == now) { return None; }
        let line = self.line(row)?;
        let mut claims = now.iter().map(|s| Sentence { when: s.when.clone(), claim: s.claim.clone() });
        let first = claims.next()?;
        Some(std::iter::once(Sentence { when: None, claim: Claim::FromLine { line, claim: Box::new(first.claim) } }).chain(claims).collect())
    }

    /// No way from this row comes back to the caller (`panic!`, `exit`, `loop {}`).
    fn never_goes_on(&self, m: &Mark, row: usize) -> bool {
        // (A macro's own statements belong to no row: where the lines into the dot end.)
        let own = self.points.get(&row).filter(|all| !all.is_empty()).cloned();
        let from = own.unwrap_or_else(|| m.path.on.iter().map(|c| match c.at { SegmentPoint::Before(l) | SegmentPoint::After(l) => l, SegmentPoint::Edge { to, .. } => to }).collect());
        !from.is_empty() && !from.iter().any(|l| self.reached(*l, &[]).iter().any(|r| matches!(self.body[r.block].terminator().kind, TerminatorKind::Return | TerminatorKind::TailCall { .. }) && *r == self.body.terminator_loc(r.block)))
    }

    fn last_row(&self) -> usize { use crate::row_space::RowOf; self.tcx.end_row_of(self.body.span.source_callsite()).0 }

    fn junction(&self, m: &Mark) -> Option<Text> {
        let p = m.column()?.places.first()?;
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
        let mut text = self.where_paths_meet(first, &on, p, name.text.as_str(), row, end).map_or(vec![], |claims| std::iter::once(Claim::PathsMeet).chain(claims).map(Sentence::from).collect());
        let parts = self.where_paths_part(&on, p, row);
        if !parts.is_empty() { text.push(Claim::PathsPart.into()); text.extend(parts); }
        Some(text)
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
        let at = |spot: Spot| self.state(None, p, name, row, Some(spot), end);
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

    /// What happens to the variable next on each of the ways from here, until
    /// they are together again.
    fn where_paths_part(&self, on: &[Location], p: &PlaceId, row: usize) -> Text {
        let reached: Vec<BTreeSet<Location>> = on.iter().map(|l| self.reached(*l, &[])).collect();
        let shared: BTreeSet<Location> = reached.iter().skip(1).fold(reached.first().cloned().unwrap_or_default(), |a, b| a.intersection(b).copied().collect());
        let given = on.iter().map(|l| self.steps(*l, None)).reduce(|a, b| a.into_iter().filter(|s| b.contains(s)).collect()).unwrap_or_default();
        let mut found: BTreeMap<(usize, Next), (Location, Vec<&Event<'_>>)> = BTreeMap::new();
        for from in on.iter().filter(|l| !shared.contains(*l)) {
            let touches: Vec<(&Event<'_>, Next)> = self.events.iter().filter_map(|e| Some((e, self.next(e, p)?))).collect();
            let stops: Vec<Location> = touches.iter().map(|(e, _)| e.ev.occurrence.at).chain(shared.iter().copied()).collect();
            let near = self.reached(*from, &stops);
            for (e, next) in touches.into_iter().filter(|(e, _)| near.contains(&e.ev.occurrence.at) && !shared.contains(&e.ev.occurrence.at)) {
                found.entry((e.row, next)).or_insert((*from, vec![])).1.push(e);
            }
        }
        found.into_iter().filter_map(|((r, does), (from, events))| {
            let (when, sure) = self.on_which_ways(&[from], &given, &events, row);
            // (On this way for sure: then the way itself is the condition.)
            let when = when.or_else(|| self.way_name(from, &given, row));
            let e = events[0];
            let q = e.ev.place.as_ref()?;
            // (Of the whole value only what the column shows of it.)
            let what = if q.contains(p) { p } else { q };
            let line = Some(self.line(r)?).filter(|l| !when.as_ref().is_some_and(|c| c.clause().ends_with(&format!(" on L{l}"))));
            Some(Sentence { when, claim: Claim::Next { what: self.named(what, e.ev.occurrence.at), does, line, sure } })
        }).collect()
    }

    fn way_name(&self, from: Location, given: &[Step], row: usize) -> Option<Case> {
        let step = self.steps(from, None).into_iter().find(|s| !given.contains(s))?;
        self.name(step, row, from).map(Case)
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

    fn next(&self, e: &Event<'_>, p: &PlaceId) -> Option<Next> {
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
