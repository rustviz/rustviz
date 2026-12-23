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

/// A pattern's variable gets its value.
fn binds(c: &Claim) -> bool {
    use super::claim::{By, To};
    matches!(c, Claim::Moves { to: To::Place(_), .. } | Claim::Goes { .. } | Claim::CopiedTo { into: false, .. } | Claim::CopiedFromInside { .. } | Claim::Arrives { .. } | Claim::BorrowMade { by: By::Holder(_), .. })
}
/// A sentence that has a form with "may".
pub(super) fn can_be(c: &Claim) -> bool {
    matches!(c, Claim::OutOfScope { .. } | Claim::PartOutOfScope { .. } | Claim::Moves { .. } | Claim::Goes { .. } | Claim::CopiedTo { .. } | Claim::CopiedFromInside { .. } | Claim::Arrives { .. } | Claim::BorrowMade { .. } | Claim::Gets { .. } | Claim::GetsNew { .. } | Claim::CopiedToCaller { .. } | Claim::GetsResult { .. })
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
        let drops: Vec<&Event<'_>> = groups.iter().flat_map(|g| &g.1).copied().filter(|e| matches!(e.ev.fact, Fact::Drop { at_reassign: false, .. })).collect();
        let mut told: Vec<(String, Said)> = vec![];
        // What happens on ways without a name, as something that may happen.
        let (mut nameless, mut perhaps) = (false, Vec::<Claim>::new());
        for ((mut s, es), everywhere) in groups.into_iter().zip(everywhere) {
            if es.iter().all(|e| self.never_comes(e)) {
                if !told.iter().any(|t| t.1 == Claim::WayNeverRuns.into()) { told.push((String::new(), Claim::WayNeverRuns.into())); }
                continue;
            }
            let named = if everywhere || es.iter().all(|e| self.in_a_guard(e.ev, line)) { Some(String::new()) } else { self.heading(&es, line).or_else(|| self.whoever_comes(line, &es.iter().map(|e| self.point(e.ev)).filter(|p| p.1.is_none()).collect::<Vec<_>>()).then(String::new)) };
            // Its ways have no name: what one of them does must not stand there alone.
            // (Ways that have met since: "may", not their old condition.)
            let met = named.as_ref().is_some_and(|n| super::meets::past(n));
            let Some(head) = named.filter(|_| !met) else { nameless = true; let c = self.perhaps(&es, &drops, met, s); perhaps.extend(c.iter().cloned()); if !c.is_empty() { told.push((String::new(), c.into())); } continue };
            // (A guard decides: it can happen, and what follows from it is the arm's.)
            let guard = self.guard_before(es[0].ev, line).is_some_and(|g| head.to_lowercase().ends_with(&g.to_lowercase()));
            if guard {
                if let Said::Claims(c) = &mut s { if let [first, ..] = &mut c[..] { if binds(first) { let f = Claim::May(Box::new(first.clone())); told.push((String::new(), f.into())); c.remove(0); } } }
                if s != Said::Claims(vec![]) { told.push(("In this arm, ".into(), s)); }
                continue;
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
            s.claims().into_iter().map(move |claim| Sentence { when: when.clone(), claim })
        }).collect();
        if nameless {
            // (The end of one value, told once for all of its ways: as it may be.)
            let what = |c: &Claim| match c { Claim::OutOfScope { what, .. } | Claim::IfScopeEnds { what, .. } => Some(what.clone()), _ => None };
            let ends: Vec<Name> = perhaps.iter().filter_map(what).collect();
            let of_the_end = |c: &Claim| matches!(c, Claim::DroppedIfThere | Claim::DroppedIfNeeded | Claim::LeftDropped | Claim::LeftDroppedIfAny | Claim::NothingLeft | Claim::ItMovedOut { .. } | Claim::MovedBefore { .. } | Claim::RestDropped { .. });
            let (mut over, mut kept, mut said) = (false, vec![], vec![]);
            for x in out {
                match what(&x.claim) { Some(w) => { over = ends.contains(&w); if over && !said.contains(&w) { said.push(w); } } None if !of_the_end(&x.claim) => over = false, _ => {} }
                if !over && !kept.contains(&x) { kept.push(x); }
            }
            let last = perhaps.iter().scan(None, |now, c| { if let Some(w) = what(c) { *now = Some(w); } else if !of_the_end(c) { *now = None; } Some((now.clone(), c)) }).filter(|(w, _)| w.is_some()).map(|(_, c)| c.clone()).fold(Vec::<Claim>::new(), |mut v, c| { if !v.contains(&c) || !matches!(c, Claim::OutOfScope { .. }) && said.len() > 1 { v.push(c); } v });
            kept.extend(last.into_iter().map(Sentence::from));
            out = kept;
        }
        // Two fields leave together: what that means for the whole, once.
        let after = |s: &Sentence| s.when.is_none() && matches!(s.claim, Claim::CantUseAfter { .. });
        if let Some(last) = out.iter().rposition(after).filter(|i| matches!(out[*i].claim, Claim::CantUseAfter { whole: true, .. })) {
            let one = out[last].clone();
            let mut n = 0;
            out.retain(|s| { n += 1; n > last || *s != one });
        }
        out
    }

    /// A dot tells its own variable's side. Who borrows from another variable
    /// says so on its own dot; and several that borrow from this one are one
    /// sentence, with one for their ends if all of them end on this line.
    fn own_side(&self, text: Text, m: &Mark, column: &Column, line: usize) -> Text {
        use super::claim::{By, Names, Then};
        let Some(own) = self.which(m, column) else { return text };
        let mine = |n: &Name| n.place.as_ref().is_none_or(|p| p.local == own.local);
        let is = |n: &Name| n.place.as_ref().is_some_and(|p| p.local == own.local);
        let some = |n: &Names| match n { Names::All(v) | Names::One(v) => v.iter().any(mine) };
        // (Of another variable, and not kept by this one.)
        let foreign = |c: &Claim| { let c = if let Claim::May(c) = c { &**c } else { c }; match c {
            Claim::BorrowMade { by, what, then, .. } => !mine(what) && !matches!(by, By::Holder(h) | By::Closure(h) if mine(h)) && !matches!(then, Then::Keeps { who, .. } | Then::For(who) if some(who)) && !matches!(then, Then::Into(h) if mine(h)),
            _ => false,
        } };
        let goes_on = |c: &Claim| matches!(c, Claim::IfMatches { .. } | Claim::CanKeep { .. } | Claim::MayComeFrom { .. } | Claim::BorrowLasts(_));
        let mut kept: Text = vec![];
        let mut out = false;
        for s in &text {
            out = foreign(&s.claim) || out && goes_on(&s.claim) && !matches!(&s.claim, Claim::IfMatches { who, .. } if matches!(who, Names::All(v) | Names::One(v) if v.iter().any(is)));
            if !out { kept.push(s.clone()); }
        }
        let mut text = if kept.is_empty() { text } else { kept };
        // Several variables that borrow from it on this line.
        let made = |s: &Sentence| match &s.claim { Claim::BorrowMade { by: By::Holder(h), what, how, .. } if is(what) && !is(h) => Some((h.clone(), what.clone(), *how, s.when.clone())), _ => None };
        let Some((_, first, how, when)) = text.iter().find_map(made) else { return text };
        let all: Vec<(Name, Name)> = text.iter().filter_map(made).filter(|x| x.2 == how && x.3 == when).fold(vec![], |mut v, x| { if !v.iter().any(|(h, _)| *h == x.0) { v.push((x.0, x.1)); } v });
        if all.len() < 2 { return text; }
        // (Parts of it that have no name apart are told as the whole.)
        let what = if all.iter().all(|x| x.1 == first) && !first.starts_with("one of ") { first } else { self.column_as(own, self.told(column)) };
        let held: Vec<rustc_middle::mir::Local> = all.iter().filter_map(|x| x.0.place.as_ref().map(|p| p.local)).collect();
        let loans: Vec<_> = self.events.iter().filter(|e| e.row == line).filter_map(|e| if let Fact::Borrow { loan, .. } = e.ev.fact { self.loan(loan) } else { None })
            .filter(|l| l.lender_place.as_ref().is_some_and(|p| p.local == own.local) && self.keeper(l).is_some_and(|k| held.contains(&k.local))).collect();
        let over = loans.len() >= all.len() && loans.iter().all(|l| { let mut e = self.events.iter().filter(|e| matches!(e.ev.fact, Fact::BorrowEnd { loan, .. } if loan == l.loan)).peekable(); e.peek().is_some() && e.all(|e| e.row == line) });
        let at = text.iter().position(|s| made(s).is_some()).unwrap_or(0);
        let many = all.len();
        text.retain(|s| !made(s).is_some_and(|x| x.2 == how && x.3 == when) && !(over && matches!(&s.claim, Claim::BorrowEnds { how: h, line: None, of, .. } if *h == how && of.iter().all(is))));
        let one = Claim::BorrowMade { by: By::Holders(all.into_iter().map(|x| x.0).collect()), what, how, then: Then::Made };
        let said = std::iter::once(one).chain(over.then_some(Claim::AllEnd { many })).map(|claim| Sentence { when: when.clone(), claim });
        let at = at.min(text.len());
        text.splice(at..at, said);
        text
    }

    /// What these events say if all that is known is that they can happen here.
    fn perhaps(&self, es: &[&Event<'_>], drops: &[&Event<'_>], met: bool, s: Said) -> Vec<Claim> {
        let e = es[0];
        match (&e.ev.fact, s) {
            (Fact::BorrowEnd { .. }, Said::End { how, of, .. }) => vec![Claim::MayEnd { how, of }],
            (Fact::Drop { .. } | Fact::ScopeEnd { .. }, Said::Claims(c)) => match c.into_iter().next() {
                Some(Claim::OutOfScope { what, .. }) => {
                    // (Of all the ways that end it here: is there something to drop always, never, or on some?)
                    use crate::facts::left::ToDrop;
                    let Some(p) = e.ev.place.as_ref().filter(|p| self.needs_drop(p)) else { return vec![Claim::OutOfScope { what, drops: Drops::Nothing }] };
                    let left: Vec<Option<ToDrop>> = drops.iter().filter(|d| d.ev.place.as_ref() == Some(p)).flat_map(|d| match self.to_drop(p, d.ev.occurrence.at, d.ev.occurrence.exit, d.row) { Some(t) => t.any().into_iter().map(|w| Some(w.0)).collect(), None => vec![None] }).collect();
                    let all = |x: ToDrop| !left.is_empty() && left.iter().all(|l| *l == Some(x));
                    // (Nothing of it can have moved out before: then it is dropped, whichever way came here.)
                    let here: Vec<rustc_middle::mir::Location> = self.points.get(&e.row).into_iter().flatten().copied().chain(drops.iter().map(|d| d.ev.occurrence.at)).collect();
                    let moved = self.events.iter().any(|m| matches!(m.ev.fact, Fact::Move { .. }) && m.ev.place.as_ref().is_some_and(|q| q.contains(p) || p.contains(q)) && here.iter().any(|h| self.can_reach(m.ev.occurrence.at, *h)));
                    let noun = || self.noun(p).filter(|n| !matches!(n.as_str(), "value" | "tuple" | "array" | "closure"));
                    if all(ToDrop::Whole) && met && !moved { return vec![Claim::OutOfScope { what, drops: noun().map_or(Drops::Value, Drops::Noun) }]; }
                    if all(ToDrop::Whole) && !met { return vec![Claim::IfScopeEnds { what, noun: self.noun(p).filter(|n| !matches!(n.as_str(), "value" | "tuple" | "array" | "closure")) }]; }
                    let rest = if all(ToDrop::Nothing) { None } else if left.iter().any(|l| matches!(l, Some(ToDrop::Rest | ToDrop::Perhaps) | None)) { Some(Claim::LeftDroppedIfAny) } else { Some(Claim::DroppedIfThere) };
                    std::iter::once(Claim::OutOfScope { what, drops: Drops::Nothing }).chain(rest).collect()
                }
                Some(c @ (Claim::PartOutOfScope { .. } | Claim::OnlyThisEnds { .. })) => vec![c],
                _ => vec![],
            },
            (Fact::TempDrop { place, .. }, _) => vec![Claim::TemporaryMaybe { noun: self.noun(place).unwrap_or_else(|| "value".into()) }],
            (_, Said::Claims(c)) => {
                // (With a new value goes the old one.)
                let old = c.iter().any(|c| matches!(c, Claim::Old(super::claim::OldOne::Value | super::claim::OldOne::ValueOf { .. } | super::claim::OldOne::Dropped | super::claim::OldOne::Rest | super::claim::OldOne::IfAny)));
                c.into_iter().take(1).filter(can_be).map(|c| Claim::May(Box::new(c))).chain(old.then_some(Claim::Old(super::claim::OldOne::IfAny))).collect()
            }
            _ => vec![],
        }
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
    /// Which variable of a column a mark is about, where several of one name
    /// share it: the one the mark was asked for, else the one its events name,
    /// else the one declared last.
    pub(super) fn which<'c>(&self, m: &Mark, c: &'c Column) -> Option<&'c PlaceId> {
        if c.places.len() < 2 { return c.places.first(); }
        let same = |q: &PlaceId| c.places.iter().find(|p| *p == q).or(c.places.iter().find(|p| p.local == q.local));
        let asked = m.asked.as_ref().filter(|_| m.column() == Some(c)).and_then(|a| same(&a.place));
        let named = || self.events.iter().filter(|e| m.events.iter().any(|t| matches(e, t, false))).find_map(|e| {
            let to = match &e.ev.dest { Some(crate::facts::FactDest::Place(p) | crate::facts::FactDest::ClosurePlace(p)) => same(p), _ => None };
            to.or_else(|| same(e.ev.place.as_ref()?))
        });
        asked.or_else(named).or_else(|| self.on_the_line(&c.places, m.rows?.0.0))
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
    /// The point a line's text is asked at, and the facts' own sample there.
    fn along(&self, m: &Mark, line: usize, column: &[PlaceId], name: &str) -> (Option<Spot>, Option<&'a State>) {
        let Some(at) = m.asked.as_ref().and_then(|a| self.last_of(&m.path.from).or(Some(a.at))) else { return (None, None) };
        (Some(self.where_drawn(at, line, column)), self.state_at(at).filter(|s| s.state.contains_key(name)))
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
        let text = self.own_side(self.tell(items, line), m, column, line);
        let is_argument = |p: &PlaceId| (1..=self.body.arg_count).contains(&p.local.as_usize()) && p.projection.is_empty();
        if let Some(p) = self.which(m, column).filter(|p| is_argument(p) && m.without.contains(&Without::ParameterArrives)) {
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

    /// A piece of a line. (Which rows its way leaves out says nothing about the
    /// variable: only where nothing else can be said.)
    fn stretch(&self, m: &Mark, column: &Column, line: usize, end: usize) -> Text {
        let text = self.state_along(m, column, line, end);
        if text.is_empty() && m.state.is_some_and(|s| s.waits) { return self.waiting(m, line, end).map(Sentence::from).into_iter().collect(); }
        text
    }
    /// What can be done with the value along it.
    fn state_along(&self, m: &Mark, column: &Column, line: usize, end: usize) -> Text {
        let text = |claims: Option<Vec<Claim>>| claims.into_iter().flatten().map(Sentence::from).collect::<Text>();
        let Some(p) = self.on_the_line(&column.places, line) else { return vec![] };
        let known = column.places.iter().find_map(|p| self.facts.column(p).filter(|c| c.place == *p));
        let (at, state) = self.along(m, line, &column.places, known.map_or(self.told(column), |c| c.name.as_str()));
        if std::env::var_os("RV3_ACCOUNT_WHY").is_some() {
            eprintln!("ACCOUNT {} {line}-{end}: {:?} {:?}, at {at:?}, known {}, state {:?}", self.told(column), m.path, m.state, known.is_some(), state.map(|s| s.state.get(self.told(column))));
        }
        let one = m.asked.is_some();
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
        // (Beside another way: what it is, not whether anything still uses it.)
        if matches!(m.kind, MarkKind::Line { beside: true }) && claims.iter().any(|c| matches!(c, Claim::NotUsedAnyMore { .. })) {
            claims = self.plainly(p).unwrap_or_else(|| vec![Claim::Holds { what: self.column_as(p, name), owns: self.needs_drop(p), noun: self.noun(p).filter(|n| n != "value") }]);
        }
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
        if claims.iter().any(|c| matches!(c, Claim::MayLack { .. })) { return None; }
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

    /// The text of a line beside rows that only another path runs: it holds on
    /// the path that skips them.
    fn passing(&self, text: Text, by: Option<Claim>) -> Text {
        let Some(Claim::Skips { from: a, to: b, .. }) = by else { return text };
        // (One that names its way already, or isn't about a state.)
        if text.is_empty() || text.iter().any(|s| s.when.is_some() || matches!(s.claim, Claim::Skips { .. } | Claim::MayLack { .. } | Claim::WayNeverRuns | Claim::NeverRuns | Claim::NotInScope { .. } | Claim::FromLine { .. })) { return text; }
        let case = Case(if a == b { format!("On the path that skips L{a}, ") } else { format!("On the path that skips L{a} to L{b}, ") });
        text.into_iter().map(|s| Sentence { when: Some(case.clone()), ..s }).collect()
    }

    /// A line that goes on beside code its way doesn't run: which rows of it.
    /// Not the row of the condition, pattern or loop head it has just passed,
    /// nor one that runs once the ways are together again. None is left: then
    /// nothing is said about rows.
    fn waiting(&self, m: &Mark, line: usize, end: usize) -> Option<Claim> {
        // (A point of this very piece: `on` can name one before the ways part.)
        let at: Vec<super::paths::Point> = m.asked.iter().map(|a| a.at).chain(m.path.from.iter().filter(|_| m.asked.is_none()).map(|c| c.at)).map(|c| self.cut_point(c)).collect();
        if at.is_empty() { return None; }
        let backs: Vec<super::paths::Point> = self.backs().iter().map(|&(b, h)| (self.body.terminator_loc(b), Some(h))).collect();
        // (In this pass of a loop: what the next one runs is no news here.)
        let before = |l: &Location| at.iter().any(|p| p.0 == *l || self.goes_on((*l, None), p.0, &backs));
        let behind = |l: &Location| at.iter().any(|p| self.goes_on(*p, *l, &backs));
        let (mut best, mut now): (Vec<usize>, Vec<usize>) = (vec![], vec![]);
        for (row, code) in self.code_between(line, end) {
            // (Where the arms are together again, the rest of their code can
            // stand on an arm's own row.)
            let left_out: Vec<&Location> = code.iter().filter(|l| !before(l) && !behind(l)).collect();
            let skipped = !left_out.is_empty() && code.iter().all(|l| !before(l) && (!behind(l) || left_out.iter().any(|o| self.goes_on((**o, None), *l, &backs))));
            if !skipped { now.clear(); } else { now.push(row); }
            if now.len() > best.len() { best = now.clone(); }
        }
        // (The point can lie behind the place where the ways are together again,
        // as at a `continue`: then by the arms, between the two dots.)
        if let (true, Some(own)) = (best.is_empty(), m.path.arms.last()) {
            let owner = self.tcx.local_def_id_to_hir_id(self.facts.def_id.as_local()?).owner;
            let arms = self.arm_rows(rustc_hir::HirId { owner, local_id: rustc_hir::ItemLocalId::from_u32(own.branch) });
            let of = |mine: bool| arms.iter().filter(move |(i, _)| (*i == own.index) == mine).flat_map(|(_, r)| r.clone()).collect::<std::collections::BTreeSet<usize>>();
            let (ours, others) = (of(true), of(false));
            let last = arms.iter().map(|(_, r)| *r.end()).max()?;
            // (Behind the whole branch: what an arm that jumps away leaves out.)
            let jumps = |r: &usize| *r > last && self.points.contains_key(r);
            best = (line + 1..end).filter(|r| !ours.contains(r) && (others.contains(r) || jumps(r))).collect();
            if best.last().zip(best.first()).is_some_and(|(b, a)| b - a + 1 != best.len()) { best.clear(); }
        }
        // (`if x { continue; }`: a jump alone has no code. The way that goes on
        // past it doesn't jump.)
        if best.is_empty() {
            let jumps = self.jump_rows();
            best = jumps.range(line + 1..end).copied().collect();
            if (line + 1..end).any(|r| self.points.contains_key(&r) && !jumps.contains(&r)) { best.clear(); }
        }
        Some(Claim::Skips { from: self.line(*best.first()?)?, to: self.line(*best.last()?)?, tested: false })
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
        // (Its ends say whose borrow it can tell.)
        let ends: Vec<_> = [m.on.as_ref(), m.to.as_ref()].into_iter().flatten().filter_map(End::column).flat_map(|c| &c.places).map(|p| p.local).collect();
        let starts = m.on.as_ref().and_then(End::column).is_some_and(|c| !c.places.is_empty());
        let its = |loan: usize| !starts || self.loan(loan).and_then(|l| l.lender_place.as_ref()).is_none_or(|p| ends.contains(&p.local) || p.projection.contains(&crate::facts::EndProjection::Deref));
        found.retain(|e| match &e.ev.fact { Fact::Borrow { loan, .. } => its(*loan), _ => true });
        found.sort_by_key(|e| e.order);
        let one = |e: &Event<'_>| {
            let p = match (&e.ev.place, &e.ev.fact) {
                (Some(p), _) => p.clone(),
                (None, Fact::BorrowEnd { loan, .. }) => self.loan(*loan)?.lender_place.clone()?,
                _ => return None,
            };
            let c = self.facts.column(&p).map_or(label, |c| c.name.as_str());
            if let (Fact::Borrow { loan, .. }, true) = (&e.ev.fact, e.row < line) { return self.borrow_for(e, *loan, line, m.to.as_ref().and_then(End::column).and_then(|c| c.places.iter().find(|p| self.declared_on(p.local) == Some(line)).or(c.places.first())).map(|p| p.local)).map(Said::Claims); }
            // (`change(*price)`: what is copied is behind the reference.)
            let behind = p.projection.split_last().filter(|(l, _)| **l == crate::facts::EndProjection::Deref).map(|(_, q)| crate::facts::PlaceId { local: p.local, projection: q.to_vec() })
                .filter(|q| self.is_ref(q) && self.facts.column(&p).is_none()).and_then(|q| self.facts.column(&q)).map(|c| format!("*{}", c.name));
            self.event(e, &[p], behind.as_deref().unwrap_or(c), Rel::Is)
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
        let Some(c) = m.to.as_ref().and_then(End::column).and_then(|to| { let q = self.which(m, to); self.facts.columns.iter().find(|c| Some(&c.place) == q).or(self.facts.columns.iter().find(|c| to.places.contains(&c.place))) }) else { return text };
        if m.on == Some(End::Caller) { return self.parameter(&c.place, &c.name).into_iter().map(Sentence::from).collect(); }
        // A result that arrives through a hidden step.
        let items: Vec<_> = self.events.iter().filter(|e| e.row == line && matches!(e.ev.fact, Fact::Init { .. })
            && e.ev.place.as_ref().is_some_and(|p| *p == c.place)).filter_map(|e| Some((e, one(e)?))).collect();
        let text = self.tell(items, line);
        if !text.is_empty() { return text; }
        let items: Vec<_> = self.events.iter().filter(|e| e.row == line && matches!(e.ev.fact, Fact::Borrow { loan, .. }
            if its(loan) && self.loan(loan).is_some_and(|l| self.keeper(l).is_some_and(|k| k == c.place)))).filter_map(|e| Some((e, one(e)?))).collect();
        let text = self.tell(items, line);
        if text.is_empty() && from_call { self.prepared(label, c, line).unwrap_or_default() } else { text }
    }

    /// The variables of these rows whose name no other variable has there.
    fn alone(&self, from: usize, to: usize) -> std::collections::BTreeSet<rustc_middle::mir::Local> {
        use crate::row_space::RowOf;
        let base = |n: &str| n.trim_end_matches(|c: char| ('₀'..='₉').contains(&c) || c == '\u{e000}').to_owned();
        // (Where a name can be meant: from its declaration to the end of its scope.)
        let Some(id) = self.facts.def_id.as_local() else { return Default::default() };
        let tree = self.tcx.region_scope_tree(id);
        let there: Vec<(rustc_middle::mir::Local, String)> = self.declared.keys().filter_map(|l| {
            let start = self.declared_on(*l)?;
            let end = tree.var_scope(self.declared.get(l)?.local_id).map(|v| self.tcx.end_row_of(v.span(self.tcx, tree).source_callsite()).0)?;
            (start <= to && end >= from).then(|| Some((*l, base(self.facts.bindings.locals.get(l)?))))?
        }).collect();
        there.iter().filter(|(l, n)| !there.iter().any(|(o, m)| o != l && m == n)).map(|x| x.0).collect()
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
    /// The variables of each function by rustc's number, for the page's data: "the value inside Some" names none.
    pub vars: BTreeMap<u32, BTreeMap<usize, String>>,
}

impl Texts {
    /// The claims of each element that has any, by its id on the page; and as
    /// `repaired` the ids whose text the page had to read anew.
    pub(crate) fn as_data(&self, marks: &Marks) -> serde_json::Value {
        // (Each name with the variable it is about.)
        fn with_vars(v: &mut serde_json::Value, vars: &BTreeMap<usize, String>) {
            match v {
                serde_json::Value::Object(o) => {
                    let var = o.get("place").and_then(|p| p.get("local")).and_then(serde_json::Value::as_u64).and_then(|l| vars.get(&(l as usize))).cloned();
                    if let (Some(var), true) = (var, o.contains_key("text")) { o.insert("var".into(), var.into()); } else { o.values_mut().for_each(|v| with_vars(v, vars)); }
                }
                serde_json::Value::Array(a) => a.iter_mut().for_each(|v| with_vars(v, vars)),
                _ => {}
            }
        }
        let none = BTreeMap::new();
        let told = |n: usize| { let mut v = serde_json::to_value(&self.claims[n]).unwrap_or_default(); with_vars(&mut v, marks.list[n].body.and_then(|b| self.vars.get(&b)).unwrap_or(&none)); v };
        marks.elements.iter().filter(|(_, n)| !self.claims[*n].is_empty()).map(|(id, n)| (id.clone(), told(*n)))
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
        if let (MarkKind::Header, Some(c)) = (m.kind, m.column()) {
            if let Some(a) = m.body.and_then(|b| accounts.get(&b)) { texts[n] = a.head(c).into_iter().map(Sentence::from).collect(); }
            continue;
        }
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
            (MarkKind::Line { .. }, Some(c)) => {
                let text = a.stretch(m, c, line, end);
                // (Another piece of it stands beside this one and shows something else, on the rows
                // this one only passes.)
                let beside = m.state.is_some_and(|s| s.waits) && marks.list.iter().any(|o| matches!(o.kind, MarkKind::Line { .. }) && o.body == m.body && o.column() == m.column() && o.state.is_some_and(|s| !s.waits && (Some(s.shows) != m.state.map(|s| s.shows) || o.because != m.because))
                    && o.rows.is_some_and(|(x, y)| x.0 < end && y.0 > line && (x.0 > line || y.0 < end)));
                if beside { a.passing(text, a.waiting(m, line, end)) } else { text }
            }
            (MarkKind::Bracket, Some(c)) => a.stretch(m, c, line, end),
            (MarkKind::Arrow | MarkKind::Call | MarkKind::Function, _) => a.arrow(m, line),
            _ => vec![],
        };
        if a.gave_up.get() > gave_up { too_many += 1; }
    }
    super::closures::tell(&accounts, &marks.list, &mut texts);
    super::meets::tell(&accounts, &marks.list, &mut texts);
    super::arrows::tell(&accounts, &marks.list, &mut texts);
    let repaired = super::rest::tell(&accounts, &marks.list, &mut texts);
    super::scope::keep(&mut texts);
    let of = marks.list.iter().zip(&texts).map(|(m, t)| {
        let plain = m.body.and_then(|b| accounts.get(&b)).zip(m.rows).map(|(a, (x, y))| a.alone(x.0, y.0)).unwrap_or_default();
        super::claim::PLAIN.set(plain);
        crate::expr_visitor_utils::display_text(&print(t))
    }).collect();
    super::claim::PLAIN.take();
    Texts { of, claims: texts, repaired, unlinked, unnamed: accounts.values().map(|a| a.unnamed.get()).sum(), too_many,
        vars: accounts.iter().map(|(id, a)| (*id, a.facts.bindings.locals.iter().map(|(l, n)| (l.as_usize(), n.trim_end_matches(|c: char| ('₀'..='₉').contains(&c)).to_owned())).collect())).collect() }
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
