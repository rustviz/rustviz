//! Joins the marks of the drawn page to the account and writes both texts.
//! The drawing hands its marks over as a list (`facts::marks`): each says
//! which events it stands for, and which points a line runs between.
use super::*;
use crate::facts::effects::{EffectId, EffectKind, EffectSlot};
use crate::facts::marks::{Column, Cut, End, Mark, MarkKind, Marks, Shows, Without};
use super::claim::{print, Claim, Drops, How, Name, Sentence, Text};
use super::say::{Rel, Said, When};
use super::ways::{Case, Spot};
use crate::facts::{Fact, SegmentPoint};
use std::fmt::Write;

/// Whether a mark's event is this one. `loose`: at the same place of the
/// graph, whichever way on, and of the same kind.
pub(super) fn matches(e: &Event<'_>, id: &EffectId, loose: bool) -> bool {
    let (mine, its) = (&e.ev.occurrence, &id.occurrence);
    let kind = EffectKind::of(&e.ev.fact);
    if loose { return mine.at == its.at && (kind == id.role || id.role == EffectKind::ValueTransfer); }
    if mine != its || kind != id.role { return false; }
    match (&e.ev.fact, &id.slot) {
        (Fact::Borrow { loan, .. } | Fact::BorrowEnd { loan, .. } | Fact::HoldEnd { loan, .. }, slot) =>
            matches!(slot, EffectSlot::Loan(l) if l.loan == *loan),
        (_, EffectSlot::Operand(_)) => true,
        (_, EffectSlot::Place(p)) => e.ev.place.as_ref() == Some(p),
        _ => false,
    }
}

impl Account<'_, '_> {
    /// What several events say, in the order of the graph: what holds on
    /// more ways once, each with the ways it holds on.
    fn tell(&self, items: Vec<(&Event<'_>, Said)>, line: usize) -> Text {
        let mut groups: Vec<(Said, Vec<&Event<'_>>)> = vec![];
        for (e, mut s) in items {
            // (On a mark further down: it has happened up there.)
            if let Said::End { line: at @ None, .. } = &mut s { if e.row < line && !self.exhausted(e.ev) && (!self.loop_begins(e.row) || self.made_on_its_row(e)) { *at = self.line(e.row); } }
            match groups.iter_mut().find(|g| g.0 == s) { Some(g) => g.1.push(e), None => groups.push((s, vec![e])) }
        }
        // A borrow that ends on every way over the row, on each for its own
        // reason, ends here whatever way is taken, on each of the marks.
        let mut everywhere = vec![false; groups.len()];
        for (i, (s, es)) in groups.iter_mut().enumerate() {
            let (Said::End { why, still, when: When::Every, .. }, Fact::BorrowEnd { loan, .. }) = (s, &es[0].ev.fact) else { continue };
            if !es.iter().all(|e| matches!(&e.ev.fact, Fact::BorrowEnd { loan: l, .. } if l == loan)) || self.heading(es, line).as_deref() == Some("") { continue; }
            let all: Vec<&Event<'_>> = self.events.iter().filter(|e| e.row == es[0].row && matches!(&e.ev.fact, Fact::BorrowEnd { loan: l, .. } if l == loan)).collect();
            if all.len() < 2 || self.heading(&all, line).as_deref() != Some("") { continue; }
            if !self.same_end(&all) { *why = None; still.clear(); }
            everywhere[i] = true;
        }
        let mut told: Vec<(String, Said)> = vec![];
        for ((s, es), everywhere) in groups.into_iter().zip(everywhere) {
            if es.iter().all(|e| self.never_comes(e)) {
                if !told.iter().any(|t| t.1 == Claim::WayNeverRuns.into()) { told.push((String::new(), Claim::WayNeverRuns.into())); }
                continue;
            }
            let named = if everywhere { Some(String::new()) } else { self.heading(&es, line) };
            let Some(mut head) = named.or_else(|| self.loose.get().then(|| "On some of the paths here, ".to_owned())) else { self.unnamed.set(self.unnamed.get() + 1); continue };
            // A borrow from before the loop ends once, not on each pass.
            let mut s = s;
            if let Said::End { when, .. } = &mut s {
                if let When::Case(c) = when.clone() {
                    *when = When::Every;
                    let pass = c.0.starts_with("On ");
                    if head.is_empty() || head == "On each pass, " && pass { head = c.0; }
                    else if head.starts_with("When ") && c.0 == "On the first pass, " { head = format!("{} for the first time, ", head.trim_end_matches(", ")); }
                    // (Through a reference rustc keeps no borrow that some ways would have.)
                    else if es.iter().all(|e| matches!(e.ev.fact, Fact::BorrowEnd { loan, .. } if !self.is_tracked(loan))) { continue; }
                    else { *when = When::Some; }
                }
            }
            // Loans that end for one reason end in one sentence.
            if let Said::End { why, how, of, still, when, line: at } = &s {
                if let Some((h, Said::End { why: b, how: k, of: o, still: t, when: u, line: v })) = told.last_mut() {
                    if *h == head && at == v && b == why && k == how && u == when { for n in of { if !o.contains(n) { o.push(n.clone()); } } for c in still { if !t.contains(c) { t.push(c.clone()); } } continue; }
                }
            }
            // ("After the last pass" says the reason already.)
            if let (Said::End { line, .. }, Fact::BorrowEnd { loan, .. }) = (&mut s, &es[0].ev.fact) { if head.starts_with("After the ") && self.loan(*loan).is_some_and(|l| self.for_a_loop(l)) { *line = None; } }
            if let Said::End { why, .. } = &mut s { if head.starts_with("After the ") && *why == Some(super::claim::Why::LoopOver) { *why = None; } }
            told.push((head, s));
        }
        // (Two borrows of one place that end together: the reason says it for both.)
        let reasons: Vec<(String, How, Vec<Name>)> = told.iter().filter_map(|(h, s)| match s { Said::End { why: Some(_), how, of, .. } => Some((h.clone(), *how, of.clone())), _ => None }).collect();
        told.retain(|(h, s)| !matches!(s, Said::End { why: None, how, of, .. } if reasons.iter().any(|r| r.0 == *h && r.1 == *how && of.iter().all(|o| r.2.contains(o)))));
        let mut out: Text = told.into_iter().flat_map(|(head, s)| {
            let when = (!head.is_empty()).then_some(Case(head));
            s.claims().into_iter().map(move |claim| {
                // (The way it happens on is the sentence's own already.)
                let claim = match claim {
                    Claim::DroppedWhen { noun, when: w } if w.is_some() && w == when => Claim::DroppedWhen { noun, when: None },
                    Claim::LeftDroppedWhen { when: w } if Some(&w) == when.as_ref() => Claim::LeftDropped,
                    c => c,
                };
                Sentence { when: when.clone(), claim }
            })
        }).collect();
        // Two fields leave together: what that means for the whole, once.
        let after = |s: &Sentence| s.when.is_none() && matches!(s.claim, Claim::CantUseAfter { .. });
        if let Some(last) = out.iter().rposition(after).filter(|i| matches!(out[*i].claim, Claim::CantUseAfter { whole: true, .. })) {
            let one = out[last].clone();
            let mut n = 0;
            out.retain(|s| { n += 1; n > last || *s != one });
        }
        out
    }

    /// The events of a column on a row, with their sentences: those of the
    /// row itself, and those a mark names although their row has no mark.
    fn slice<'e>(&'e self, column: &[PlaceId], label: &str, row: usize, named: &dyn Fn(&Event<'_>) -> bool) -> Vec<(&'e Event<'e>, Said)> {
        let mut out: Vec<(&Event<'_>, Rel, Said)> = vec![];
        for e in self.events.iter().filter(|e| e.row == row || e.row < row && matches!(e.ev.fact, Fact::BorrowEnd { .. }) && named(e)) {
            if matches!(e.ev.fact, Fact::Drop { .. } | Fact::ScopeEnd { .. }) && self.gone_before(e) { continue; }
            let rel = e.ev.place.as_ref().and_then(|p| self.rel(column, p));
            let said = match (&e.ev.fact, rel) {
                (Fact::Borrow { loan, .. } | Fact::BorrowEnd { loan, .. }, _) => {
                    // The loan's two sides: its lender and who holds it.
                    let Some(l) = self.loan(*loan) else { continue };
                    let mine = |p: &PlaceId| column.iter().any(|c| c == p || c.contains(p));
                    let holds = if matches!(e.ev.fact, Fact::Borrow { .. }) { self.keeper(l).is_some_and(|k| mine(&k) || column.iter().any(|c| k.contains(c)) && l.direct_holders.iter().any(mine)) }
                        else { e.ev.loan_holders.iter().any(mine) || e.ev.end_places.iter().any(|p| mine(&p.id())) };
                    let lends = l.lender_place.as_ref().is_some_and(|p| self.rel(column, p).is_some_and(|r| r != Rel::Whole || matches!(e.ev.fact, Fact::Borrow { .. })));
                    if !holds && !lends { continue; }
                    // A copy of a reference concerns only the two that share it.
                    if !lends && self.copied(l).is_some() && !matches!(&e.ev.dest, Some(crate::facts::FactDest::Place(p)) if mine(p)) { continue; }
                    // The loop holds it, not the variable it hands out.
                    if !lends && self.looped(l) { continue; }
                    // The holder's own first value names all it borrows.
                    if !lends && matches!(e.ev.fact, Fact::Borrow { .. }) && !column.iter().any(|c| self.is_ref(c)) { continue; }
                    self.event(e, column, label, Rel::Is).map(|s| (Rel::Is, s))
                }
                (_, Some(r)) => self.event(e, column, label, r).map(|s| (r, s)),
                // The same write, seen from what is written.
                _ => self.written_through(e).filter(|(_, to, _)| to.iter().any(|(q, _)| column.iter().any(|c| q.contains(c) || c.contains(q))))
                    .and_then(|_| self.event(e, e.ev.place.as_slice(), label, Rel::Is)).map(|s| (Rel::Behind, s)),
            };
            if let Some((r, s)) = said { out.push((e, r, s)); }
        }
        // The end of a whole value speaks for its parts.
        let ends = |e: &Event<'_>| matches!(e.ev.fact, Fact::Drop { at_reassign: false, .. } | Fact::ScopeEnd { .. });
        let whole = out.iter().any(|(e, r, _)| ends(e) && *r == Rel::Is);
        let over = out.iter().any(|(e, r, _)| ends(e) && *r == Rel::Whole);
        out.retain(|(e, r, _)| !ends(e) || *r == Rel::Is || !whole && (*r == Rel::Whole || !over));
        out.into_iter().map(|(e, _, s)| (e, s)).collect()
    }
}

impl Account<'_, '_> {
    /// A field whose value is ready before its struct is.
    pub(super) fn completed(&self, c: &crate::facts::ColumnInfo, line: usize) -> Option<Claim> {
        let whole = self.events.iter().find(|e| e.row >= line && matches!(e.ev.fact, Fact::Init { .. }) && e.ev.place.as_ref().is_some_and(|p| p.contains(&c.place)))?;
        Some(Claim::Completed { what: self.column_as(&c.place, &c.name), whole: self.column_as(&PlaceId::local(c.place.local), c.name.split('.').next()?), line: self.line(whole.row)? })
    }
    /// A call's result that waits for the value it becomes a part of.
    fn prepared(&self, f: &str, c: &crate::facts::ColumnInfo, line: usize) -> Option<Text> {
        let whole = self.events.iter().find(|e| e.row >= line && matches!(e.ev.fact, Fact::Init { .. }) && e.ev.place.as_ref().is_some_and(|p| p.contains(&c.place)))?;
        let from = self.events.iter().filter(|e| e.row == line).map(|e| e.ev.occurrence.at).next().or_else(|| self.body.basic_blocks.indices().map(|b| self.body.terminator_loc(b))
            .find(|l| { use crate::row_space::RowOf; self.tcx.row_of(self.body.source_info(*l).span.source_callsite()).0 == line }))?;
        self.reaches_always(from, &[self.point(whole.ev)]).then(|| self.tell(vec![(whole, self.delivered(f, c, line).into())], line)).filter(|t| !t.is_empty())
    }
}


impl<'a> Account<'a, '_> {
    pub(super) fn cut_point(&self, c: SegmentPoint) -> super::paths::Point {
        match c { SegmentPoint::Before(l) | SegmentPoint::After(l) => (l, None), SegmentPoint::Edge { from, to } => { let (l, n) = self.edge(from, to); if n.is_some() { (l, n) } else { (from, None) } } }
    }
    /// (An edge can also lead to the next statement of the same block.)
    pub(super) fn edge(&self, from: Location, to: Location) -> Spot {
        if from.statement_index < self.body[from.block].statements.len() { (to, None) } else { (from, Some(to.block)) }
    }
    /// Several variables of one name can share a column: the one declared last.
    fn on_the_line<'p>(&self, places: &'p [PlaceId], line: usize) -> Option<&'p PlaceId> {
        let row = |p: &PlaceId| self.declared.get(&p.local).map(|id| { use crate::row_space::RowOf; self.tcx.row_of(self.tcx.hir_span(*id)).0 });
        places.iter().filter(|p| row(p).is_some_and(|r| r <= line)).max_by_key(|p| row(p)).or(places.first())
    }
    /// A line from a row on starts behind all the row still does, as long
    /// as there is one way on and no later row begins.
    fn behind_row(&self, from: Spot, line: usize, to: usize, leg: Option<crate::facts::marks::Arm>, own: &[PlaceId], stop: &[Location]) -> Spot {
        let mut best = from;
        let mut now = from;
        for _ in 0..400 {
            let at = match now {
                (_, Some(b)) => {
                    // (Where ways meet, the line would stand for the others too.)
                    let ways = self.body.basic_blocks.predecessors()[b].iter().filter(|p| self.executable(**p).contains(&b)).count();
                    if ways > 1 {
                        // (Unless they meet where the line's own arm begins: `else` after `a && b`.)
                        let arms = |l| self.bodies_around(l);
                        let Some(first) = self.next_point(b.start_location(), line, to) else { return best };
                        // Only if the ways meet inside the line's own arm. (At a loop's
                        // head the other way is a later pass.)
                        let there = arms(first);
                        let head = self.body.basic_blocks.predecessors()[b].iter().any(|p| self.body.basic_blocks.dominators().dominates(b, *p));
                        if std::env::var_os("RV3_ACCOUNT_WHY").is_some() { eprintln!("ACCOUNT ways meet at {b:?} for {line}-{to}: head {head} first {first:?} in {there:?} from {:?}", arms(from.0)); }
                        // (Not where another arm of the same test ends.)
                        let ends = self.body.basic_blocks.predecessors()[b].iter().filter(|p| !self.body[**p].is_cleanup).any(|p| self.arms_on(self.body.terminator_loc(*p), b).iter().any(|a| there.iter().any(|t| t.branch == a.branch && t.index != a.index)));
                        // (Nor if the line has entered its arm already.)
                        let entered = from.1.is_some_and(|n| self.facts.entered(from.0, Some(n.start_location())).is_some());
                        // (The piece beside the first line of a `loop` is in the loop: it holds on
                        // every pass.)
                        if head && !ends && self.loop_begins(line) && self.always_enters(b) { best = (b.start_location(), None); now = best; continue; }
                        if head || ends || entered || there.is_empty() || !arms(from.0).iter().all(|a| there.contains(a)) { return best; }
                        best = (b.start_location(), None);
                    }
                    b.start_location()
                }
                (l, None) => l,
            };
            // (Where the piece ends, the next one begins.)
            if stop.contains(&at) { return best; }
            let mut here = false;
            // (Behind a `return` the variable is gone; the line ends before that.)
            if let Some(rustc_middle::mir::StatementKind::StorageDead(l)) = self.body[at.block].statements.get(at.statement_index).map(|s| &s.kind) { if own.iter().any(|p| p.local == *l) { return best; } }
            for e in self.events.iter().filter(|e| self.point(e.ev) == (at, None)) {
                if e.row > line {
                    return best;
                }
                here |= e.row == line;
            }
            now = if at.statement_index < self.body[at.block].statements.len() { (at.successor_within_block(), None) } else {
                match self.executable(at.block)[..] {
                    [one] => {
                        (at, Some(one))
                    }
                    // The line goes into a body: it stands for the way in.
                    ref ways => {
                        let next = |w: &rustc_middle::mir::BasicBlock| self.next_row(w.start_location(), line).filter(|r| *r <= to);
                        let nearest = ways.iter().filter_map(next).min();
                        let into: Vec<_> = ways.iter().filter(|w| nearest.is_some() && next(w) == nearest).collect();
                        if std::env::var_os("RV3_ACCOUNT_WHY").is_some() { eprintln!("ACCOUNT ways at {at:?} for {line}-{to}: {:?}", ways.iter().map(|w| (*w, self.next_row(w.start_location(), line))).collect::<Vec<_>>()); }
                        // (A lane names its arm.)
                        let own: Vec<_> = ways.iter().filter(|w| leg.is_some() && self.facts.entered(at, Some(w.start_location())).map(|a| crate::facts::marks::Arm { branch: a.branch.local_id.as_u32(), index: a.index }) == leg).collect();
                        let one = match (&own[..], &into[..]) { ([one], _) => *one, (_, [one]) => *one, _ => return best };
                        best = (at, Some(*one));
                        // (A pattern's test goes into its arm through an empty block, from
                        // where the borrow checker also sees the next arm.)
                        while let (_, Some(b)) = best {
                            if !self.body[b].statements.is_empty() || !matches!(self.body[b].terminator().kind, rustc_middle::mir::TerminatorKind::FalseEdge { .. }) { break; }
                            let [real] = self.executable(b)[..] else { break };
                            best = (self.body.terminator_loc(b), Some(real));
                        }
                        now = best;
                        continue;
                    }
                }
            };
            if here { best = now; }
        }
        best
    }
    /// The first place on the straight way on that belongs to a row of the line.
    fn next_point(&self, mut at: Location, line: usize, to: usize) -> Option<Location> {
        for _ in 0..400 {
            if self.points.range(line + 1..=to).any(|(_, l)| l.contains(&at)) { return Some(at); }
            at = if at.statement_index < self.body[at.block].statements.len() { at.successor_within_block() } else {
                let [one] = self.executable(at.block)[..] else { return None };
                one.start_location()
            };
        }
        None
    }
    /// The first later row on the straight way on.
    fn next_row(&self, mut at: Location, line: usize) -> Option<usize> {
        for _ in 0..400 {
            if let Some(r) = self.points.range(line + 1..).find(|(_, l)| l.contains(&at)).map(|p| *p.0) { return Some(r); }
            at = if at.statement_index < self.body[at.block].statements.len() { at.successor_within_block() } else {
                let [one] = self.executable(at.block)[..] else { return None };
                one.start_location()
            };
        }
        None
    }
    /// Of the edges a piece starts with, the one the others lead to: paths that
    /// meet on its first row have met there.
    fn last_of(&self, from: &[Cut]) -> Option<SegmentPoint> {
        let ends = |c: &Cut| match c.at { SegmentPoint::Edge { from, to } => (from, self.edge(from, to)), SegmentPoint::Before(l) | SegmentPoint::After(l) => (l, (l, None)) };
        from.iter().max_by_key(|b| from.iter().filter(|a| a.at != b.at && { let (at, (_, spot)) = (ends(b).0, ends(a)); self.before_next_pass(spot.1.map_or(spot.0, |b| b.start_location()), at) }).count()).map(|c| c.at)
    }
    /// Where a piece of a line is asked: on the edge its state was read on, and
    /// from there to the end of what its first row still does. Nothing on the
    /// way touches the column (else the piece would end there), and where the
    /// way divides, it hasn't yet.
    fn where_drawn(&self, at: SegmentPoint, line: usize, column: &[PlaceId]) -> Spot {
        use rustc_middle::mir::{StatementKind as S, TerminatorKind as T};
        let mut best = match at {
            SegmentPoint::Edge { from, to } => self.edge(from, to),
            SegmentPoint::After(l) if l.statement_index < self.body[l.block].statements.len() => (l.successor_within_block(), None),
            SegmentPoint::Before(l) | SegmentPoint::After(l) => (l, None),
        };
        let mut now = best;
        let mut seen = std::collections::BTreeSet::new();
        loop {
            let l = now.1.map_or(now.0, |b| b.start_location());
            if !seen.insert(l) { return best; }
            // (Other ways come in here: the line would stand for those too.)
            if now.1.is_some_and(|b| self.preds(b).len() > 1) { return best; }
            if column.iter().any(|c| self.touches(c.local, |reads, writes| reads.contains(&l) || writes.contains(&(l, None)))) { return best; }
            let statement = self.body[l.block].statements.get(l.statement_index);
            // (Storage markers and jumps have a whole block's span, and do nothing.)
            let does = match statement {
                Some(s) => !matches!(s.kind, S::StorageLive(_) | S::StorageDead(_) | S::Nop | S::FakeRead(..) | S::PlaceMention(_) | S::AscribeUserType(..) | S::Coverage(_)),
                None => !matches!(self.body[l.block].terminator().kind, T::Goto { .. } | T::FalseEdge { .. } | T::FalseUnwind { .. }),
            };
            if does && self.row_at(l) != line { return best; }
            now = if statement.is_some() { (l.successor_within_block(), None) } else {
                let [one] = self.executable(l.block)[..] else { return best };
                (l, Some(one))
            };
            if does { best = now; }
        }
    }
    /// The state along a line: read at the last observation of its run that
    /// is not below the line's first row.
    fn along(&self, m: &Mark, line: usize, to: usize, column: &[PlaceId], name: &str) -> (Option<Spot>, Option<&'a State>) {
        // (One answer: the edge the drawing read the line's state on.)
        if std::env::var_os("RV3_ONE").is_some() && m.asked.is_some() {
            if let Some(at) = self.last_of(&m.path.from).or(m.asked.as_ref().map(|a| a.at)) {
                let state = self.state_at(at).filter(|s| s.state.contains_key(name));
                return (Some(self.where_drawn(at, line, column)), state);
            }
        }
        let mut best: Option<(usize, rustc_middle::mir::Location, usize, SegmentPoint)> = None;
        // (Of a line along one way: a point from which its end can come only on
        // the next pass of a loop is on another way. A lane's points lie on its
        // arm's way, wherever the next piece begins.)
        let leg = m.path.arms.last().copied().filter(|_| matches!(m.kind, MarkKind::Line { beside: true }));
        let guarded = leg.is_some_and(|l| self.guard_below(l.branch, l.index, line));
        // (Between the parts of a condition: behind what the last one above has done.)
        let between = leg.and_then(|l| self.between_tests(l.branch, l.index, line));
        let entered = |s: &Spot| guarded || leg.is_none_or(|l| self.arms_at(*s).iter().any(|a| a.branch.local_id.as_u32() == l.branch && a.index == l.index));
        // (An end on a loop's way out lies behind the loop.)
        let again = |p: Location| m.path.to.iter().any(|c| self.can_reach(match c.at { SegmentPoint::Edge { to, .. } => to, SegmentPoint::Before(l) | SegmentPoint::After(l) => l }, p));
        let backs: Vec<super::paths::Point> = self.backs().iter().map(|&(b, h)| (self.body.terminator_loc(b), Some(h))).collect();
        let ends: Vec<Location> = m.path.to.iter().map(|c| match c.at { SegmentPoint::Before(l) | SegmentPoint::After(l) => l, SegmentPoint::Edge { from, .. } => from }).collect();
        for &Cut { at: c, row } in m.path.from.iter().chain(&m.path.on) {
            if row > line { continue; }
            let p = self.cut_point(c);
            let fits = leg.is_some() && entered(&p) || ends.is_empty() || ends.iter().any(|e| p.0 == *e || self.goes_on(p, *e, if again(p.0) { &backs } else { &[] }));
            if !fits { continue; }
            let (at, after) = match c { SegmentPoint::Before(l) => (l, 0), SegmentPoint::After(l) => (l, 1), SegmentPoint::Edge { from, .. } => (from, 2) };
            let key = (row, at, after, c);
            // The later one on the way: what the graph says, not the row.
            let later = best.as_ref().is_none_or(|b| {
                // (The line begins on this row: a point of it counts before one above.)
                // (But not one in a loop that is closed on it: the line comes out of the loop.)
                let straight = |p: Spot| !self.closed_by(p.0, line) || ends.is_empty() || ends.iter().any(|e| p.0 == *e || self.goes_on(p, *e, &backs));
                let rank = |c: SegmentPoint, r: usize| (straight(self.cut_point(c)), r == line);
                let (mine, its) = (rank(c, row), rank(b.3, b.0));
                if mine != its && (mine.1 || its.1) { return mine > its; }
                if b.1.block == at.block { return (at.statement_index, after) >= (b.1.statement_index, b.2); }
                match (self.goes_on(self.cut_point(b.3), at, &[]), self.goes_on(self.cut_point(c), b.1, &[])) {
                    (true, false) => true,
                    // (In a loop: the line's own start comes first in the list.)
                    (true, true) => key.0 > b.0,
                    // (On another way, or before it: the line's start counts.)
                    _ => false,
                }
            });
            if later { best = Some(key); }
        }
        // (The column's own event on the line's first row, where no point was taken
        // behind it: a value nobody reads.)
        if best.as_ref().is_none_or(|b| b.0 < line) {
            let mine = |e: &&Event<'_>| e.row == line && matches!(e.ev.fact, Fact::Init { .. }) && e.ev.place.as_ref().is_some_and(|p| column.iter().any(|c| c.contains(p) || p.contains(c)));
            if let Some(e) = self.events.iter().filter(mine).filter(|e| best.as_ref().is_none_or(|b| self.goes_on(self.cut_point(b.3), e.ev.occurrence.at, &backs)) && ends.iter().any(|to| self.goes_on(self.point(e.ev), *to, &backs))).last() {
                if leg.is_none() && !ends.is_empty() { best = Some((line, e.ev.occurrence.at, 1, SegmentPoint::After(e.ev.occurrence.at))); }
            }
        }
        // (Some samples hold only the columns they were taken for.)
        let sampled = |p: SegmentPoint| self.state_at(p).filter(|s| s.state.contains_key(name));
        let first = rustc_middle::mir::START_BLOCK.start_location();
        // (No observation of its own: only a parameter's first line is sure.)
        let enters = line == self.facts.first_line && column.iter().any(|c| (1..=self.body.arg_count).contains(&c.local.as_usize()));
        let start = m.path.to.first().map(|c| c.at).filter(|_| best.is_none() && !enters);
        if best.is_none() && start.is_none() && !enters {
            return (None, None);
        }
        // (A piece without a point of its own ends where the next begins.)
        let cut = best.map(|b| b.3).or(start).unwrap_or(SegmentPoint::Before(first));
        let near: Spot = match cut {
            SegmentPoint::Before(l) => (l, None),
            SegmentPoint::Edge { from, to } => self.edge(from, to),
            SegmentPoint::After(l) if l.statement_index < self.body[l.block].statements.len() => (l.successor_within_block(), None),
            SegmentPoint::After(l) => {
                // (Behind a test: the way that goes by this line's rows.)
                let ways = self.executable(l.block);
                let by = |r: &usize, b: &rustc_middle::mir::BasicBlock| self.points.get(r).into_iter().flatten().any(|p| self.goes_on((l, Some(*b)), *p, &backs));
                let ends_by = |b: &rustc_middle::mir::BasicBlock| ends.iter().any(|e| self.goes_on((l, Some(*b)), *e, &backs));
                (l, ways.iter().find(|b| ends_by(b) && !ways.iter().all(ends_by)).copied().or_else(|| (line..=to).find_map(|r| ways.iter().find(|b| by(&r, b) && !ways.iter().all(|o| by(&r, o)))).copied()).or(ways.first().copied()))
            }
        };
        // (On the last row of a loop: where the way leaves it.)
        let near = best.filter(|b| leg.is_none() && b.0 < line).and_then(|_| self.loop_exit(line, &ends)).filter(|x| self.goes_on(near, x.0, &backs)).unwrap_or(near);
        // (The points of the row where this piece ends belong to the next one.)
        let stop: Vec<Location> = ends.iter().copied().chain(m.path.on.iter().filter(|c| c.row > line && c.row <= to).map(|c| match c.at { SegmentPoint::Before(l) | SegmentPoint::After(l) => l, SegmentPoint::Edge { from, .. } => from })).collect();
        let (short, far) = (self.behind_row(near, line, to, leg, column, &stop), self.behind_row(near, line, to, leg, column, &[]));
        // (The row's own events can lie on either side of a point the drawing
        // took: what the line shows says which side is meant.)
        let shown = |spot: &Spot| match (m.state, column.first()) { (Some(s), Some(p)) => alike(self.permission(p, name, *spot, line), s.shows), _ => true };
        // (What its first row still does comes before the line, wherever the
        // drawing took its points.)
        let early = short != far && leg.is_none() && { let at = short.1.map_or(short.0, |b| b.start_location()); let behind = far.1.map_or(far.0, |b| b.start_location());
            self.events.iter().any(|e| e.row == line && matches!(e.ev.fact, Fact::BorrowEnd { .. } | Fact::HoldEnd { .. }) && { let p = self.point(e.ev); self.before_next_pass(at, p.0) && self.reaches_always(at, &[p]) && self.goes_on(p, behind, &backs) }) };
        let mut sides = if early { vec![far, short] } else { vec![short, far] };
        // (`else` after `a && let Some(x) = b`: from the place on where all the ways into it have met.)
        if let Some(met) = leg.and_then(|l| self.ways_meet(l.branch, l.index)).filter(|p| ends.iter().all(|e| p == e || self.goes_on((*p, None), *e, &backs) || self.goes_on((*e, None), *p, &backs)) && { let near = near.1.map_or(near.0, |b| b.start_location()); start.is_some() && self.goes_on((*p, None), near, &backs) || self.before_next_pass(near, *p) }) {
            let met = (met, None);
            sides.insert(0, met);
            sides.insert(0, self.behind_row(met, line, to, leg, column, &stop));
        }
        if start.is_some() { sides.push(near); }
        if sides.iter().any(entered) { sides.retain(entered); } else if let Some(l) = leg {
            // (The piece ends before the test: its arm begins on the test's own way out.)
            let edges: Vec<Spot> = self.facts.switches.iter().filter(|s| s.branch.is_some_and(|b| b.local_id.as_u32() == l.branch) && s.arm == Some(l.index)).map(|s| (s.edge.switch, Some(s.edge.successor))).collect();
            if !edges.is_empty() { sides = edges.into_iter().flat_map(|e| [self.behind_row(e, line, to, leg, column, &[]), e]).collect(); }
        }
        let spot = if let Some(b) = between { b } else if short == far && start.is_none() && leg.is_none() {
            // (The end of a temporary's borrow can come after all the row's code.)
            if shown(&short) { short } else { self.further_on(short, &ends, &mut |s| shown(s)).unwrap_or(short) }
        } else {
            // (A lane that leaves by a jump is drawn to the jump: what it shows
            // is so before the way's own end of it.)
            let over = leg.is_some() && column.first().is_some_and(|p| matches!(self.content(p, far, line), Some(super::ways::Told::One(super::ways::Content::Empty))));
            sides.iter().copied().find(shown).or_else(|| if over { self.before(near, &mut |s| shown(s) && entered(s)) } else { None }).unwrap_or(far)
        };
        // The one line of a variable that no arm touches runs beside a body its
        // own way skips: what it says has to hold there.
        let spot = if matches!(m.kind, MarkKind::Line { beside: false }) {
            // (Not where the variable itself is gone.)
            self.beside(spot, line, to).filter(|s| column.first().is_some_and(|p| !matches!(self.content(p, *s, line), Some(super::ways::Told::One(super::ways::Content::Empty)) | None))).unwrap_or(spot)
        } else { spot };
        // What a line says holds between its rows. If its own point can't come
        // to the next one (it lies where another way leaves), that row counts.
        let below: Vec<Location> = self.points.range(line + 1..=to).flat_map(|(_, l)| l.iter().copied()).collect();
        let spot = if matches!(m.kind, MarkKind::Line { beside: false }) && !below.is_empty() && !below.iter().any(|p| self.can_reach(spot.1.map_or(spot.0, |b| b.start_location()), *p)) {
            below.first().map(|p| (*p, None)).filter(|s| column.first().is_some_and(|p| !matches!(self.content(p, *s, line), Some(super::ways::Told::One(super::ways::Content::Empty)) | None))).unwrap_or(spot)
        } else { spot };
        if std::env::var_os("RV3_ACCOUNT_WHY").is_some() { eprintln!("ACCOUNT line {name} {line}-{to} near {near:?} spot {spot:?}"); }
        // Walk on to the next sampled point, as long as nothing happens to the column.
        if spot == near { if let Some(s) = sampled(cut) { return (Some(spot), Some(s)); } }
        let mut at = match spot {
            (from, Some(to)) => { if let Some(s) = sampled(SegmentPoint::Edge { from, to: to.start_location() }) { return (Some(spot), Some(s)); } to.start_location() }
            (l, None) => l,
        };
        for _ in 0..200 {
            if let Some(s) = sampled(SegmentPoint::Before(at)) { return (Some(spot), Some(s)); }
            let touched = self.events.iter().any(|e| e.ev.occurrence.at == at && e.ev.place.as_ref().is_some_and(|p| self.rel(column, p).is_some())
                && !matches!(e.ev.fact, Fact::Copy { .. }));
            if touched { break; }
            if let Some(s) = sampled(SegmentPoint::After(at)) { return (Some(spot), Some(s)); }
            if at.statement_index < self.body[at.block].statements.len() { at = at.successor_within_block(); continue; }
            let next = self.executable(at.block);
            let [one] = next[..] else { break };
            at = one.start_location();
        }
        let row = self.facts.rows.iter().find(|r| r.line == line).filter(|r| r.arms.is_empty() && r.after.state.contains_key(name));
        (Some(spot), row.map(|r| &r.after))
    }
}

/// Today's text and state of each element, by its id: the trial shows them
/// beside its own text. (Nothing is decided by them.)
fn today(svg: &str) -> Vec<(String, String, String)> {
    let Ok(doc) = roxmltree::Document::parse(svg) else { return vec![] };
    let get = |n: roxmltree::Node<'_, '_>, k: &str| n.attribute(k).unwrap_or("").to_owned();
    doc.descendants().filter(|n| n.has_attribute("data-rv-id")
        && matches!(n.attribute("data-rv-kind"), Some("dot" | "line" | "branch_line" | "arrow" | "call" | "fn" | "bracket")))
        .map(|n| (get(n, "data-rv-id"), get(n, "data-rv-state"), get(n, "data-tooltip-text").replace('\n', " "))).collect()
}

impl Account<'_, '_> {
    /// A dot: what happens to its column on its row. An event that several
    /// dots could tell is told once, by the one that stands for it.
    fn dot(&self, marks: &[Mark], n: usize, column: &Column, line: usize) -> Text {
        if self.facts.dead_lines.contains(&line) { return vec![Claim::NeverRuns.into()]; }
        let (m, places) = (&marks[n], &column.places[..]);
        let label = self.told(column);
        let names = |i: usize, e: &Event<'_>, loose: bool| marks[i].events.iter().any(|t| matches(e, t, loose));
        let mine: Vec<usize> = (0..marks.len()).filter(|&i| marks[i].kind == MarkKind::Dot && marks[i].column().is_some_and(|c| c.hash == column.hash)).collect();
        let mut items = self.slice(places, label, line, &|e| names(n, e, false));
        let twins: Vec<usize> = mine.iter().copied().filter(|&i| marks[i].rows.map(|r| r.0) == m.rows.map(|r| r.0)).collect();
        let me = twins.iter().position(|&i| i == n);
        items.retain(|(e, _)| {
            if names(n, e, false) { return true; }
            if mine.iter().any(|&i| names(i, e, false)) { return false; }
            twins.iter().position(|&i| names(i, e, true)).unwrap_or(0) == me.unwrap_or(0)
        });
        let text = self.tell(items, line);
        let is_argument = |p: &PlaceId| (1..=self.body.arg_count).contains(&p.local.as_usize()) && p.projection.is_empty();
        if let Some(p) = places.first().filter(|p| is_argument(p) && m.without.contains(&Without::ParameterArrives)) {
            return self.parameter(p, label).into_iter().map(Sentence::from).chain(text).collect();
        }
        if !text.is_empty() { return text; }
        if m.without.contains(&Without::FieldReady) {
            if let Some(w) = self.facts.columns.iter().find(|c| c.name == label).and_then(|c| self.completed(c, line)) { return vec![w.into()]; }
        }
        // A parameter without a destructor has no event of its own at the end.
        // (A function that never gets there, `exit(0)`, ends no scope.)
        if !self.returns(rustc_middle::mir::START_BLOCK.start_location()) { return text; }
        if m.without.contains(&Without::ScopeEnds) && matches!(places, [p] if is_argument(p)) {
            return vec![Claim::OutOfScope { what: self.column_as(&places[0], label), drops: Drops::Nothing }.into()];
        }
        text
    }

    /// A piece of a line: what can be done with the value along it.
    fn stretch(&self, m: &Mark, column: &Column, line: usize, end: usize) -> Text {
        let text = |claims: Option<Vec<Claim>>| claims.into_iter().flatten().map(Sentence::from).collect::<Text>();
        if m.state.is_some_and(|s| s.waits) { if let Some(w) = self.waiting(m, line, end) { return vec![w.into()]; } }
        let Some(p) = self.on_the_line(&column.places, line) else { return vec![] };
        let known = column.places.iter().find_map(|p| self.facts.column(p).filter(|c| c.place == *p));
        let (at, state) = self.along(m, line, end, &column.places, known.map_or(self.told(column), |c| c.name.as_str()));
        if std::env::var_os("RV3_ACCOUNT_WHY").is_some() {
            eprintln!("ACCOUNT {} {line}-{end}: {:?} {:?}, at {at:?}, known {}, state {:?}", self.told(column), m.path, m.state, known.is_some(), state.map(|s| s.state.get(self.told(column))));
        }
        let one = std::env::var_os("RV3_ONE").is_some() && m.asked.is_some();
        // (A column can stand for several variables of one name: the mark says which.)
        let p = m.asked.as_ref().filter(|_| one).map_or(p, |a| &a.place);
        let state = super::say::Seen { state, because: one.then_some(&m.because[..]), shows: m.state.map(|s| s.shows).filter(|_| one) };
        if std::env::var_os("RV3_ACCOUNT_WHO").is_some() && !m.because.is_empty() {
            eprintln!("WHO\t{}\t{line}-{end}\t{:?}\t{}", self.told(column), m.state.map(|s| s.shows), m.because.iter().flat_map(|b| &b.holders).map(|h| self.column_as(h, self.column_name(h.local).unwrap_or("?")).text).collect::<Vec<_>>().join("|"));
        }
        // (rustc refuses any use of it, though the value is there: the mark says why.)
        match state.shows {
            Some(Shows::CountedGone) => return vec![Claim::DeadCodeCounts { what: self.column_as(p, known.map_or(self.told(column), |c| c.name.as_str())) }.into()],
            Some(Shows::Refused) => if let Some(c) = state.because.and_then(|b| self.broken_by(b, p, known.map_or(self.told(column), |c| c.name.as_str()), line)) { return vec![c.into()]; },
            _ => {}
        }
        if self.facts.dead_lines.contains(&line) && self.facts.dead_lines.contains(&(line + 1)) { return vec![Claim::NeverRuns.into()]; }
        let name = known.map_or(self.told(column), |c| c.name.as_str());
        // (It has its value on every way that runs, and rustc refuses it all the
        // same: that is what the line shows.)
        if state.shows.is_none() && m.state.is_some_and(|s| s.shows == Shows::NoValue) && p.projection.is_empty() && self.let_ends(p.local).is_none_or(|r| r <= line)
            && at.is_some_and(|s| matches!(self.content(p, s, line), Some(super::ways::Told::One(super::ways::Content::Has)))) {
            return vec![Claim::DeadCodeCounts { what: self.column_as(p, name) }.into()];
        }
        let mut claims = self.state(state, p, name, line, at, end).unwrap_or_default();
        if claims.iter().any(|c| matches!(c, Claim::NotUsedAnyMore { .. })) && !self.surely_unused(p, line, end, !m.path.arms.is_empty()) { claims = self.plainly(p).unwrap_or_default(); }
        if let Some(when) = self.of_its_way(at, m, p, name, line, end, state, &claims) {
            return match when { Some(when) => claims.into_iter().map(|claim| Sentence { when: Some(when.clone()), claim }).collect(), None if self.is_ref(p) => text(self.plainly(p)), None => text(Some(claims)) };
        }
        if claims.is_empty() && std::env::var_os("RV3_ACCOUNT_WHY").is_some() { eprintln!("ACCOUNT silent {name} {line}-{end} at {at:?} sampled {} mark {m:?}", state.state.is_some()); }
        if claims.is_empty() && m.kind == MarkKind::Bracket { return text(self.plainly(p)); }
        // A bracket stands beside several rows: what it says has to hold on each.
        if m.kind == MarkKind::Bracket && end > line + 1 && !claims.is_empty() {
            let same = self.points.range(line + 1..end).all(|(r, l)| {
                let Some(at) = l.last().and_then(|l| self.next_of((*l, None)).first().copied()) else { return true };
                self.state(state, p, name, *r, Some((at, None)), end).is_none_or(|t| t == claims)
            });
            if !same { return text(self.plainly(p)); }
        }
        // A `let` can end beside the line.
        if let [Claim::NotInScope { what, .. }] = &claims[..] {
            if let Some((r, n)) = self.let_ends(p.local).filter(|r| *r < end).and_then(|r| Some((r, self.line(r)?))) {
                let behind = self.points.get(&r).and_then(|l| l.last()).and_then(|l| self.next_of((*l, None)).first().copied());
                let then = behind.and_then(|l| self.state(state, p, name, r, Some((l, None)), end)).unwrap_or_default();
                return std::iter::once(Claim::NotInScope { what: what.clone(), line: n }).chain(then.into_iter().enumerate().map(|(i, c)| if i == 0 { Claim::FromLine { line: n, claim: Box::new(c) } } else { c })).map(Sentence::from).collect();
            }
        }
        // Further down the same line a part of the value can point elsewhere,
        // or be gone.
        let points = |c: &[Claim]| c.iter().any(|c| matches!(c, Claim::IsBorrowing { .. } | Claim::HoldsBorrowing { .. } | Claim::PartsMovedOut { .. }));
        let mut last = claims.clone();
        let mut out = text(Some(claims));
        if m.kind == MarkKind::Bracket || !points(&last) { return out; }
        for (r, l) in self.points.range(line + 1..end) {
            // (Only on the line's own way.)
            let Some(at) = l.last().filter(|l| at.is_some_and(|s| self.reaches_always(s.1.map_or(s.0, |b| b.start_location()), &[(**l, None)]))).and_then(|l| self.next_of((*l, None)).first().copied()) else { continue };
            let Some(t) = self.state(state, p, name, *r, Some((at, None)), end).filter(|t| *t != last && points(t)) else { continue };
            let Some(n) = self.line(*r) else { continue };
            // ("From L7 on" stands before the first of them.)
            out.extend(t.iter().cloned().enumerate().map(|(i, c)| if i == 0 { Claim::FromLine { line: n, claim: Box::new(c) } } else { c }.into()));
            last = t;
        }
        out
    }

    /// A lane's text that isn't true on the ways beside it, where the reader
    /// can't see whose lane it is: the way it holds on (`None`: it has no
    /// short name). Nothing if the text needs none.
    fn of_its_way(&self, spot: Option<Spot>, m: &Mark, p: &PlaceId, name: &str, line: usize, end: usize, state: super::say::Seen<'_>, claims: &[Claim]) -> Option<Option<super::ways::Case>> {
        if !matches!(m.kind, MarkKind::Line { beside: true }) || claims.is_empty() { return None; }
        // (These say already on which ways.)
        if claims.iter().any(|c| matches!(c, Claim::LacksWhen { .. } | Claim::Unclear { .. } | Claim::When { .. })) { return None; }
        let own = m.path.arms.last()?;
        let branch = rustc_hir::HirId { owner: self.tcx.local_def_id_to_hir_id(self.facts.def_id.as_local()?).owner, local_id: rustc_hir::ItemLocalId::from_u32(own.branch) };
        // (Beside its own arm's code the reader is in that arm.)
        let mine = |r: usize| self.arm_rows(branch).iter().any(|(i, rows)| *i == own.index && rows.contains(&r));
        let tested = self.points.get(&line).into_iter().flatten().any(|l| self.facts.switches.iter().any(|s| s.branch == Some(branch) && s.edge.switch == *l));
        if (mine(line) && !tested || (line + 1..=end).any(mine)) && (line + 1..end).all(mine) { return None; }
        let same = self.facts.switches.iter().filter(|s| s.branch == Some(branch) && s.arm.is_some_and(|a| a != own.index)).all(|s| {
            let spot = (s.edge.switch, Some(s.edge.successor));
            self.state(state, p, name, line, Some(spot), end).is_none_or(|t| t == claims)
        });
        if same { return None; }
        let at = self.facts.switches.iter().find(|s| s.branch == Some(branch) && s.arm == Some(own.index)).map(|s| s.edge.switch)?;
        let name = self.so_far(branch, own.index, line).or_else(|| self.one_way_in(branch, own.index, spot?, line)).unwrap_or_else(|| self.arms_name(branch, &std::collections::BTreeSet::from([own.index]), line, at));
        // (Inside a loop every line is one pass's.)
        if name.as_ref().is_some_and(|n| n.starts_with("On ")) { return None; }
        Some(name.map(super::ways::Case))
    }

    /// A line that goes on beside another arm's code: which rows it skips.
    fn waiting(&self, m: &Mark, line: usize, end: usize) -> Option<Claim> {
        let own = m.path.arms.last()?;
        let branch = rustc_hir::HirId { owner: self.tcx.local_def_id_to_hir_id(self.facts.def_id.as_local()?).owner, local_id: rustc_hir::ItemLocalId::from_u32(own.branch) };
        let rows: Vec<usize> = self.arm_rows(branch).into_iter().filter(|(i, _)| *i != own.index).flat_map(|(_, r)| r).filter(|r| (line..=end).contains(r)).collect();
        let tested = rows.iter().any(|r| self.guard_on(branch, *r));
        let (a, b) = (self.line(*rows.iter().min()?)?, self.line(*rows.iter().max()?)?);
        Some(Claim::Skips { from: a, to: b, tested })
    }

    /// An arrow or a call: the events it stands for.
    fn arrow(&self, m: &Mark, line: usize) -> Text {
        let label = match &m.on {
            Some(End::Column(c)) => c.label.as_str(),
            Some(End::Function(f)) => f.as_str(),
            Some(End::Caller) => "caller",
            Some(End::Returned) => "return",
            _ => "temp",
        };
        let mut found: Vec<&Event<'_>> = vec![];
        for t in &m.events {
            let exact: Vec<_> = self.events.iter().filter(|e| matches(e, t, false)).collect();
            let near: Vec<_> = if exact.is_empty() { self.events.iter().filter(|e| matches(e, t, true)
                || matches!(&e.ev.dest, Some(crate::facts::FactDest::Call(c)) if t.occurrence.at == *c
                    && matches!(t.slot, EffectSlot::Operand(_)) && EffectKind::of(&e.ev.fact) == t.role)).collect() } else { exact };
            for e in near { if !found.iter().any(|f| std::ptr::eq(*f, e)) { found.push(e); } }
        }
        found.sort_by_key(|e| e.order);
        let one = |e: &Event<'_>| {
            let p = match (&e.ev.place, &e.ev.fact) {
                (Some(p), _) => p.clone(),
                (None, Fact::BorrowEnd { loan, .. }) => self.loan(*loan)?.lender_place.clone()?,
                _ => return None,
            };
            let c = self.facts.column(&p).map_or(label, |c| c.name.as_str());
            if let (Fact::Borrow { loan, .. }, true) = (&e.ev.fact, e.row < line) { return self.borrow_for(e, *loan, line, m.to.as_ref().and_then(End::column).and_then(|c| c.places.iter().find(|p| self.declared_on(p.local) == Some(line)).or(c.places.first())).map(|p| p.local)).map(Said::Claims); }
            self.event(e, &[p], c, Rel::Is)
        };
        let items: Vec<_> = found.into_iter().filter_map(|e| Some((e, one(e)?))).collect();
        let text = self.tell(items, line);
        if !text.is_empty() { return text; }
        let from_call = !self.is_var(label) && !label.starts_with('(');
        if matches!(m.kind, MarkKind::Arrow | MarkKind::Function) && from_call && m.on != Some(End::Returned) {
            if m.to == Some(End::Caller) {
                use rustc_middle::mir::{TerminatorKind, RETURN_PLACE};
                let whole = self.body.basic_blocks.iter().any(|b| matches!(&b.terminator().kind, TerminatorKind::Call { destination, func, .. }
                    if destination.local == RETURN_PLACE && func.const_fn_def().is_some_and(|(d, _)| self.tcx.item_name(d).as_str() == label.rsplit("::").next().unwrap_or(label))));
                let of = self.function(label);
                return vec![if whole { Claim::CallerGetsResult { caller: self.caller(), of } } else { Claim::ResultGoesOn { caller: self.caller(), of } }.into()];
            }
            if m.to.as_ref().and_then(End::column).is_some_and(|c| c.label.starts_with("(temporary")) { return vec![Claim::ResultIsTemporary { of: label.to_owned() }.into()]; }
        }
        let Some(c) = m.to.as_ref().and_then(End::column).and_then(|to| self.facts.columns.iter().find(|c| to.places.contains(&c.place))) else { return text };
        if m.on == Some(End::Caller) { return self.parameter(&c.place, &c.name).into_iter().map(Sentence::from).collect(); }
        // A result that arrives through a hidden step.
        let items: Vec<_> = self.events.iter().filter(|e| e.row == line && matches!(e.ev.fact, Fact::Init { .. })
            && e.ev.place.as_ref().is_some_and(|p| *p == c.place)).filter_map(|e| Some((e, one(e)?))).collect();
        let text = self.tell(items, line);
        if !text.is_empty() { return text; }
        let items: Vec<_> = self.events.iter().filter(|e| e.row == line && matches!(e.ev.fact, Fact::Borrow { loan, .. }
            if self.loan(loan).is_some_and(|l| self.keeper(l).is_some_and(|k| k == c.place)))).filter_map(|e| Some((e, one(e)?))).collect();
        let text = self.tell(items, line);
        if text.is_empty() && from_call { self.prepared(label, c, line).unwrap_or_default() } else { text }
    }

    /// A column's name in the source.
    pub(super) fn told<'c>(&'c self, column: &'c Column) -> &'c str {
        column.places.first().and_then(|p| self.facts.column(p)).map_or(&column.label, |c| c.name.as_str())
    }
}

/// A static has no owner and no end of its own.
pub(super) fn of_a_static(tcx: TyCtxt<'_>, name: &str) -> Text {
    let own = tcx.hir_crate_items(()).foreign_items().any(|i| tcx.item_name(i.owner_id).as_str() == name && matches!(tcx.def_kind(i.owner_id), rustc_hir::def::DefKind::Static { .. }));
    vec![Claim::Static { name: name.to_owned(), outside: own }.into()]
}

/// Two states a line shows are the same as far as both drawings tell them
/// apart: the columns draw a value that lost a part, or that rustc refuses,
/// like none.
fn alike(a: Shows, b: Shows) -> bool {
    let coarse = |s| if matches!(s, Shows::Partly | Shows::Refused) { Shows::NoValue } else { s };
    a == b || coarse(a) == coarse(b)
}

/// An element's id without its state and number: `s@L4-5:branch_line/side1`.
fn without_state(id: &str) -> String {
    let Some((head, tail)) = id.rsplit_once(':') else { return id.to_owned() };
    let rest = tail.find('/').map_or("", |i| &tail[i..]);
    format!("{head}{rest}")
}

/// The texts of a page's marks.
pub(crate) struct Texts {
    /// `of[n]` belongs to `marks.list[n]`. Empty: there is nothing to say.
    pub of: Vec<String>,
    /// The same as values, before a word of it was written.
    pub claims: Vec<Text>,
    /// Marks whose first text contradicted what they show (`rest.rs`).
    pub repaired: Vec<usize>,
    /// For the measurement: marks without a function, statements left out
    /// because their path has no short name, marks with too many paths.
    pub unlinked: usize,
    pub unnamed: usize,
    pub too_many: usize,
}

impl Texts {
    /// The claims of each element that has any, by its id on the page; and as
    /// `repaired` the ids whose text the page had to read anew.
    pub(crate) fn as_data(&self, marks: &Marks) -> serde_json::Value {
        marks.elements.iter().filter(|(_, n)| !self.claims[*n].is_empty()).map(|(id, n)| (id.clone(), serde_json::to_value(&self.claims[*n]).unwrap_or_default()))
            .chain([("repaired".to_owned(), marks.elements.iter().filter(|(_, n)| self.repaired.contains(n)).map(|(id, _)| id.as_str()).collect())]).collect::<serde_json::Map<_, _>>().into()
    }
}

/// Every mark's text. The only way in: whoever draws a page hands over its
/// marks, the functions it shows (`bodies`), the facts of the crate, and the
/// line numbers the page prints (`rows`; without them no line is named).
pub(crate) fn texts<'tcx>(
    tcx: TyCtxt<'tcx>, marks: &Marks, bodies: &[rustc_hir::def_id::DefId], facts: &crate::facts::CrateFacts, rows: Option<&crate::row_space::SvgRows>,
) -> Texts {
    let printed = rows.map(crate::row_space::SvgRows::printed).unwrap_or_default();
    let known: Vec<_> = bodies.iter().filter_map(|&id| {
        let raw = crate::portable::get_body_with_borrowck_facts(tcx, id.as_local()?);
        Some((id, raw, facts.bodies.iter().find(|f| f.def_id == id)?, rustc_mir_dataflow::move_paths::MoveData::gather_moves(&raw.body, tcx, |_| true)))
    }).collect();
    let accounts: BTreeMap<u32, Account<'_, '_>> = known.iter().map(|(id, raw, f, moves)| (id.index.as_u32(), Account::new(tcx, raw, f, moves, printed.clone()))).collect();
    let (mut unlinked, mut too_many) = (0, 0);
    let mut texts: Vec<Text> = vec![vec![]; marks.list.len()];
    for (n, m) in marks.list.iter().enumerate() {
        if let Some(End::Static(name)) = &m.on { texts[n] = of_a_static(tcx, name); continue; }
        if !matches!(m.kind, MarkKind::Dot | MarkKind::Line { .. } | MarkKind::Bracket | MarkKind::Arrow | MarkKind::Call | MarkKind::Function) { continue; }
        let (line, last) = m.rows.map_or((0, 0), |(a, b)| (a.0, b.0));
        let end = if last == line { line + 1 } else { last };
        // (An arrow from a call to the caller names no event: its row is in one function.)
        let owner = m.body.or_else(|| accounts.iter().filter(|(_, a)| (a.facts.first_line..=a.facts.last_line).contains(&line))
            .min_by_key(|(_, a)| a.facts.last_line - a.facts.first_line).map(|(id, _)| *id));
        let Some(a) = owner.and_then(|o| accounts.get(&o)) else { unlinked += 1; continue };
        let gave_up = a.gave_up.get();
        texts[n] = match (m.kind, m.column()) {
            (MarkKind::Dot, Some(c)) => a.dot(&marks.list, n, c, line),
            (MarkKind::Line { .. } | MarkKind::Bracket, Some(c)) => a.stretch(m, c, line, end),
            (MarkKind::Arrow | MarkKind::Call | MarkKind::Function, _) => a.arrow(m, line),
            _ => vec![],
        };
        if a.gave_up.get() > gave_up { too_many += 1; }
    }
    super::closures::tell(&accounts, &marks.list, &mut texts);
    super::meets::tell(&accounts, &marks.list, &mut texts);
    super::arrows::tell(&accounts, &marks.list, &mut texts);
    // What is still silent although something happens: on ways without a short name.
    for (n, m) in marks.list.iter().enumerate().filter(|(_, m)| !m.events.is_empty()) {
        let (Some(a), Some((row, _)), true) = (m.body.and_then(|b| accounts.get(&b)), m.rows, texts[n].is_empty()) else { continue };
        a.loose.set(true);
        texts[n] = match (m.kind, m.column()) { (MarkKind::Dot, Some(c)) => a.dot(&marks.list, n, c, row.0), (MarkKind::Arrow | MarkKind::Call, _) => a.arrow(m, row.0), _ => vec![] };
        a.loose.set(false);
    }
    let repaired = super::rest::tell(&accounts, &marks.list, &mut texts);
    Texts { of: texts.iter().map(|t| crate::expr_visitor_utils::display_text(&print(t))).collect(), claims: texts, repaired, unlinked, unnamed: accounts.values().map(|a| a.unnamed.get()).sum(), too_many }
}

/// Writes the text of each element, long, brief and as claims, into the file
/// `RV3_ACCOUNT_OUT`, beside what stands on the finished page (`svg`).
pub(crate) fn write(svg: &str, marks: &Marks, all: &Texts) {
    let Some(path) = std::env::var_os("RV3_ACCOUNT_OUT") else { return };
    let Texts { of: texts, claims, unlinked, unnamed, too_many, .. } = all;
    let mine: BTreeMap<&str, usize> = marks.elements.iter().map(|(id, m)| (id.as_str(), *m)).collect();
    // (Today's text stage gives a few lines another state, and with it
    // another id: those are told by their order.)
    let elements = today(svg);
    let mut stateless: BTreeMap<String, (Vec<usize>, Vec<&str>)> = BTreeMap::new();
    for (id, m) in &marks.elements { stateless.entry(without_state(id)).or_default().0.push(*m); }
    for (id, ..) in &elements { stateless.entry(without_state(id)).or_default().1.push(id); }
    let renamed = |id: &str| {
        let (ours, theirs) = stateless.get(&without_state(id))?;
        ours.get(theirs.iter().position(|t| *t == id).filter(|_| ours.len() == theirs.len())?).copied()
    };
    let mut out = String::new();
    let mut missing = vec![];
    for (id, state, text) in &elements {
        let mark = mine.get(id.as_str()).copied().or_else(|| renamed(id));
        if mark.is_none() { missing.push(id.as_str()); }
        let _ = writeln!(out, "## {id} [{state}]\ntoday: {text}\ntrial: {}", mark.map_or("", |m| &texts[m]));
        // (For whoever checks what is said, not how.)
        if let Some(c) = mark.map(|m| &claims[m]).filter(|c| !c.is_empty()) { let _ = writeln!(out, "brief: {}\nclaims: {}", crate::expr_visitor_utils::display_text(&super::claim::print_brief(c)).replace('\n', " "), serde_json::to_string(c).unwrap_or_default()); }
    }
    let _ = writeln!(out, "## summary\nmarks {} unlinked {unlinked} left_out_for_lack_of_a_name {unnamed} marks_with_too_many_paths {too_many}", elements.len());
    if let Some(w) = super::notes::warning(marks, all) { let _ = writeln!(out, "warning {w}"); }
    // (Drawn by today's text stage, not by the drawing.)
    if !missing.is_empty() { let _ = writeln!(out, "not_in_the_list {} {}", missing.len(), missing.join(" ")); }
    if let Err(e) = std::fs::write(&path, out) { eprintln!("rustviz: cannot write the account: {e}"); }
}
