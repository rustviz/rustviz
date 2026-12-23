//! The makers: one for each sentence of the closed list, and no other way to
//! make one. A maker takes an event and says what it is, never on which ways
//! it holds: that `front` finds out, for all of them, from the graph.
//!
//! What a maker can't say stands in the table of refusals, with its reason.
use super::claim::{By, Caller, Claim, How, Left, Name, Names, OldOne, Sentence, Text, Then, To as Goal, Until};
use super::say::Rel;
use super::ways::{Case, Content, Told, Ways};
use super::*;
use crate::facts::graph_lines::lines::Falls;
use crate::facts::left::ToDrop;
use crate::facts::marks::{Column, End, Mark, MarkKind, Shows, Without};
use crate::facts::{EndProjection, Fact, FactDest};
use std::collections::BTreeSet;

/// What happened, before anything is known of its ways.
struct Found<'e> { event: &'e Event<'e>, claims: Vec<Claim> }

thread_local! { static REFUSED: std::cell::RefCell<Vec<String>> = const { std::cell::RefCell::new(Vec::new()) }; }
/// The table of what a maker returned nothing for, since the last call.
pub(super) fn refusals() -> Vec<String> { REFUSED.with_borrow_mut(std::mem::take) }
fn refuse(e: &Event<'_>, why: &str) { REFUSED.with_borrow_mut(|r| r.push(format!("{}\t{:?}\t{why}", e.row, crate::facts::effects::EffectKind::of(&e.ev.fact)))); }

impl<'a> Account<'a, '_> {
    /// What is found, as text: the same thing on several ways is one sentence.
    fn compose(&self, found: Vec<Found<'_>>, line: usize) -> Text {
        let mut groups: Vec<(Vec<Claim>, Vec<&Event<'_>>)> = vec![];
        for f in found.into_iter().filter(|f| !f.claims.is_empty()) {
            match groups.iter_mut().find(|g| g.0 == f.claims && g.1[0].row == f.event.row) { Some(g) => g.1.push(f.event), None => groups.push((f.claims, vec![f.event])) }
        }
        let mut out: Text = vec![];
        // (Of a line with live code nobody asks what its dead code does.)
        let live = groups.iter().any(|g| self.ways_of(&g.1, line) != Ways::Never);
        for (mut claims, hits) in groups {
            let mut ways = self.ways_of(&hits, line);
            // (A borrow that ends on every way over the row, on each for its own reason, ends here.)
            if let (true, Fact::BorrowEnd { loan, .. }, Some(Claim::BorrowEnds { why, .. })) = (ways != Ways::All && ways != Ways::Never, &hits[0].ev.fact, claims.first_mut()) {
                let all: Vec<&Event<'_>> = self.ends_of(*loan).filter(|e| e.row == hits[0].row).collect();
                if all.len() > hits.len() && self.ways_of(&all, line) == Ways::All { if !self.same_end(&all) { *why = None; } ways = Ways::All; }
            }
            // (An arm's line: the others look at the next one, and have the borrow still.)
            if let (Ways::All, Fact::BorrowEnd { loan, .. }) = (&ways, &hits[0].ev.fact) { if let Some(c) = self.only_this_arm(*loan, hits[0]) { ways = Ways::On(c); } }
            // ("After the last pass" says the reason already.)
            if let (Ways::On(w), Some(Claim::BorrowEnds { why: why @ Some(super::claim::Why::LoopOver), .. })) = (&ways, claims.first_mut()) { if w.words().starts_with("After the ") { *why = None; } }
            let said: Vec<Sentence> = match ways {
                Ways::Never if live => vec![],
                Ways::Never => vec![Claim::WayNeverRuns.into()],
                Ways::All => claims.into_iter().map(Sentence::from).collect(),
                Ways::On(when) => {
                    // (What the pattern found goes on only if the guard lets it: "may", at the value it comes from.)
                    let guard = when.words() == "In this arm, ";
                    claims.into_iter().map(|c| if guard && binds(&c) { Claim::May(Box::new(c)).into() } else { Sentence { when: Some(when.clone()), claim: c } }).collect()
                }
                Ways::May => {
                    let may: Vec<Claim> = match &hits[0].ev.fact {
                        Fact::BorrowEnd { loan, .. } if !claims.iter().any(|c| matches!(c, Claim::BorrowEnds { .. } | Claim::MayEnd { .. })) => self.loan(*loan).map(|l| Claim::MayEnd { how: if l.kind == crate::facts::FactBorrowKind::Shared { How::Shared } else { How::Mutable }, of: vec![self.place(l.lender_place.as_ref(), &l.lender, l.issue.unwrap_or(hits[0].ev.occurrence.at))] }).into_iter().collect(),
                        _ => claims.into_iter().filter_map(may).collect(),
                    };
                    if may.is_empty() { refuse(hits[0], "its ways have met or have no name, and it has no form with may"); }
                    may.into_iter().map(Sentence::from).collect()
                }
            };
            for s in said {
                // (Two that end for one reason end in one sentence.)
                if let (Claim::BorrowEnds { why, how, of, line }, Some(Sentence { when, claim: Claim::BorrowEnds { why: w, how: h, of: o, line: l } })) = (&s.claim, out.last_mut()) {
                    if *when == s.when && why == w && how == h && line == l { for n in of { if !o.contains(n) { o.push(n.clone()); } } continue; }
                }
                if let (Claim::NotBorrowedAfter { of }, Some(Sentence { when, claim: Claim::NotBorrowedAfter { of: o } })) = (&s.claim, out.last_mut()) {
                    if *when == s.when { for n in of { if !o.contains(n) { o.push(n.clone()); } } continue; }
                }
                if !out.contains(&s) { out.push(s); }
            }
        }
        // (Each pass comes before what follows the last one, a match before none.)
        out.sort_by_key(|s| s.when.as_ref().map_or(0, |w| if w.words().starts_with("After the l") { 2 } else { usize::from(w.words().contains(" doesn’t match ")) }));
        // (Two borrows of one place that end together: the reason says it for both.)
        let reasons: Vec<(Option<Case>, How, Vec<Name>)> = out.iter().filter_map(|s| match &s.claim { Claim::BorrowEnds { why: Some(_), how, of, .. } => Some((s.when.clone(), *how, of.clone())), _ => None }).collect();
        out.retain(|s| !matches!(&s.claim, Claim::BorrowEnds { why: None, how, of, .. } if reasons.iter().any(|r| r.0 == s.when && r.1 == *how && of.iter().all(|o| r.2.contains(o)))));
        out
    }

    // ---- a variable's scope ends: 21, 22, 24, 25 ----------------------

    /// All of a mark's ends of one place at once, with the triangle's answer.
    fn over(&self, p: &PlaceId, hits: &[&Event<'_>], line: usize, triangle: Option<Falls>) -> Text {
        if hits.is_empty() || !self.needs_drop(p) { return vec![]; }
        let what = self.column_as(p, self.column_name(p.local).unwrap_or(""));
        // (`exit(0)` ends no scope.)
        let hits: Vec<&Event<'_>> = hits.iter().copied().filter(|e| !matches!(self.body[e.ev.occurrence.at.block].terminator().kind, rustc_middle::mir::TerminatorKind::Call { target: None, .. }) || !matches!(e.ev.fact, Fact::ScopeEnd { .. })).collect();
        // (An early way out before it had a value: for the reader there is no such variable yet.)
        let given = |e: &&Event<'_>| p.local.as_usize() <= self.body.arg_count || self.declared_on(p.local).is_some_and(|r| r < line) || self.events_of(p.local).any(|i| matches!(i.ev.fact, Fact::Init { .. }) && i.ev.place.as_ref().is_some_and(|q| q.local == p.local) && self.before_next_pass(i.ev.occurrence.at, Self::site(e.ev)));
        let hits: Vec<&Event<'_>> = hits.into_iter().filter(given).collect();
        if hits.is_empty() { return vec![]; }
        // (A way over this line that stays in the scope: then only some leave, by a `?`, an arm's `break`.)
        let stays = self.scope_rows(p.local).is_some_and(|r| r.1 > line) && !self.all_leave(p, line);
        // (Whoever comes to the closing brace of its scope leaves it there.)
        let closes = self.scope_rows(p.local).is_some_and(|r| r.1 == line && r.0 < line) || self.always_jumps(p, line);
        let stays = stays && !closes;
        let (when, may) = match self.ways_of(&hits, line) { Ways::Never => return vec![Claim::WayNeverRuns.into()], Ways::May if closes => (None, false), Ways::All if stays => match self.who_leaves(p, line) { Some(c) => (Some(c), false), None => (None, true) }, Ways::All => (None, false), Ways::On(c) => (Some(c), false),
            // (Whoever ends its scope here leaves: the exit on this line, by its name.)
            Ways::May => match self.who_leaves(p, line) { Some(c) => (Some(c), false), None => (None, true) } };
        // (Who still has its value is dropped on every way that comes to this dot.)
        let may = may && triangle != Some(Falls::Always);
        let triangle = triangle.filter(|_| when.is_none());
        let end = Claim::OutOfScope { what };
        // (A number, a reference, a `None`: that its scope ends changes nothing one could do.)
        let Some(rest) = self.falls(p, &hits, may, triangle) else { return vec![] };
        vec![Sentence { when: when.clone(), claim: if may { Claim::May(Box::new(end)) } else { end } }, Sentence { when, claim: rest }]
    }
    /// What is dropped of `p` at these ends, as the triangle shows it.
    /// (`triangle`: whether something is, on every way, on some or on none, says the dot's own
    /// sign; what is left of it, and where it went, say the moves.)
    fn falls(&self, p: &PlaceId, hits: &[&Event<'_>], may: bool, triangle: Option<Falls>) -> Option<Claim> {
        if !self.needs_drop(p) { return None; }
        let at = |e: &&Event<'_>| e.ev.occurrence.at;
        let mut left: BTreeSet<ToDrop> = BTreeSet::new();
        // (Where its storage ends, the drop has been.)
        let drops: Vec<&Event<'_>> = hits.iter().copied().filter(|e| matches!(e.ev.fact, Fact::Drop { .. })).collect();
        let hits = if drops.is_empty() { hits } else { &drops[..] };
        for e in hits { match self.to_drop(p, at(e), e.ev.occurrence.exit, e.row) { Some(t) => left.extend(t.any().into_iter().map(|w| w.0)), None => { left.insert(ToDrop::Perhaps); } } }
        let has = |d: ToDrop| left.contains(&d);
        let rest = has(ToDrop::Rest) || has(ToDrop::Perhaps);
        let whole = || if self.ty(p).is_some_and(|t| matches!(t.kind(), rustc_middle::ty::TyKind::Param(_) | rustc_middle::ty::TyKind::Alias(..))) { Claim::DroppedIfNeeded } else { Claim::ItsDropped { noun: self.noun(p).filter(|n| !matches!(n.as_str(), "value" | "tuple" | "array" | "closure")) } };
        let gone = || Claim::LeftDropped { moved: match self.content(p, (hits[0].ev.occurrence.at, None), hits[0].row) { Some(Told::One(Content::Parts(q))) => Some(self.parts(&q, hits[0].ev.occurrence.at)).filter(|n| n.len() < 4).unwrap_or_default(), _ => vec![] } };
        match triangle {
            Some(Falls::Always) => return Some(if rest { gone() } else { whole() }),
            Some(Falls::Sometimes) => return Some(if rest { Claim::LeftDroppedIfAny } else { Claim::DroppedIfThere }),
            _ => {}
        }
        Some(if triangle == Some(Falls::Never) || left.iter().all(|d| *d == ToDrop::Nothing) {
            // (Nothing of it moved, it just holds nothing to drop, a `None`: no triangle, no sentence.)
            let all: Vec<Content> = hits.iter().filter_map(|e| self.content(p, (at(e), None), e.row)).flat_map(|t| t.any().into_iter().cloned().collect::<Vec<_>>()).collect();
            let on: BTreeSet<usize> = all.iter().filter_map(|c| match c { Content::Moved(r) => self.line(*r), _ => None }).collect();
            if all.is_empty() || all.iter().any(|c| matches!(c, Content::Empty | Content::Has)) { return None; }
            let line = if on.len() == 1 { on.into_iter().next() } else { None };
            // (All that needed a drop moved, the rest of it didn't.)
            if let (None, Some(Told::One(Content::Parts(q)))) = (line, self.content(p, (hits[0].ev.occurrence.at, None), hits[0].row)) {
                if let [what] = &self.parts(&q, hits[0].ev.occurrence.at)[..] { return Some(Claim::PartMovedBefore { what: what.clone(), line: self.left_on(p, hits[0].ev.occurrence.at).first().copied() }); }
            }
            Claim::ItMovedOut { line, nothing_dropped: true }
        } else if has(ToDrop::Rest) || has(ToDrop::Perhaps) { if has(ToDrop::Nothing) || has(ToDrop::Perhaps) || may { Claim::LeftDroppedIfAny } else { gone() } }
        else if has(ToDrop::Nothing) || may { Claim::DroppedIfThere }
        else { whole() })
    }
    /// A field where the scope of its whole ends: only if it is dropped with it.
    fn part_over(&self, c: &PlaceId, name: &Name, whole: Name, hits: &[&Event<'_>], line: usize, triangle: Option<Falls>) -> Text {
        let (when, may) = match self.ways_of(hits, line) { Ways::Never => return vec![], Ways::All => (None, false), Ways::On(c) => (Some(c), false), Ways::May => (None, true) };
        // (What lies behind a reference stays.)
        let behind = self.lies_behind(c, 0);
        let may = may && triangle != Some(Falls::Always);
        let triangle = triangle.filter(|_| when.is_none());
        match self.falls(c, hits, may, triangle).filter(|_| !behind) {
            Some(Claim::ItMovedOut { line, .. }) => vec![Sentence { when, claim: Claim::PartMovedBefore { what: name.clone(), line } }],
            Some(claim @ Claim::PartMovedBefore { .. }) => vec![Sentence { when, claim }],
            Some(claim) => {
                let left = match claim { Claim::DroppedIfThere => Left::IfAny, Claim::LeftDropped { .. } => Left::Rest, Claim::LeftDroppedIfAny => Left::RestIfAny, _ => Left::All };
                vec![Sentence { when, claim: Claim::PartDropped { what: name.clone(), whole, left } }]
            }
            _ => { refuse(hits[0], "a field at the closing brace, nothing of it is dropped"); vec![] }
        }
    }

    // ---- a value arrives: 8, 15, 18, 20, 23 -----------------------------

    /// (`alone`: no other sentence tells it.)
    fn arrives(&self, e: &Event<'_>, p: &PlaceId, x: &Name, alone: bool) -> Vec<Claim> {
        let Fact::Init { from, reassign, .. } = &e.ev.fact else { return vec![] };
        let at = e.ev.occurrence.at;
        // 20: written through a reference.
        if let Some((through, to, how)) = self.written_through(e) {
            let element = !to.is_empty() && to.iter().all(|t| t.1.starts_with("an element of "));
            let how = if element { "exact" } else { how };
            let bare = p.projection.last() == Some(&EndProjection::Deref) && p.projection.len() == 1;
            // (Where it can point to several, or into something: the place as the source has it.)
            let part = p.projection.last() != Some(&EndProjection::Deref);
            let first = if how == "borrowed" && !part && to.len() == 1 { Claim::ChangesThrough { what: Names::One(vec![to[0].1.clone()]), inside: true, through } }
            else if (to.is_empty() || how == "borrowed") && !bare && (to.is_empty() || part) { Claim::ChangesThrough { what: Names::One(vec![self.place(Some(p), "", at)]), inside: false, through } } else if how != "borrowed" && !to.is_empty() { Claim::ChangesThrough { what: Names::One(to.into_iter().map(|t| t.1).collect()), inside: how == "inside", through } } else { Claim::ChangesBehind { through } };
            return std::iter::once(first).chain(self.old_value(e, p)).collect();
        }
        let noun = self.noun(p).filter(|n| n != "value");
        if noun.as_deref() == Some("closure") {
            let catches = self.catches(p);
            let gets = Claim::HoldsClosure { what: x.clone(), catches };
            return std::iter::once(gets).chain(reassign.then(|| self.old_value(e, p)).flatten()).collect();
        }
        // 20: a number is changed, not replaced.
        if *reassign && self.is_copy(p) && !self.is_ref(p) && !self.has_lifetime(p) { return vec![Claim::Changes { what: x.clone(), needs_mut: None }]; }
        let mut out = vec![];
        if self.is_ref(p) {
            // 18: a reference that points somewhere else now.
            let lenders = self.targets(p, self.behind(e), e.row);
            let aims = self.behind(e).and_then(|s| self.aims(p, s, e.row, &lenders));
            // (Where the borrow is made on this row, that says it.)
            if !alone && self.lent_here(e, p) { return vec![]; }
            // (A new variable gets its reference, and says what that borrows: 8 and 15.)
            if let Some((to, into)) = aims.filter(|_| *reassign) { return vec![Claim::PointsTo { what: x.clone(), to: Names::One(to.into_iter().map(|t| t.1).collect()), into }]; }
        }
        // 8
        let own = self.assigned_from(at).filter(|q| self.facts.bindings.locals.contains_key(&q.local) && !self.hidden(q.local) && self.unwrapped(e.ev, q).is_none());
        let of = self.comes_from(p, at, from);
        out.push(match (&noun, of) { _ if own.is_some() => Claim::Gets { what: x.clone(), noun: noun.clone(), from: self.place(own.as_ref(), "", at), copied: self.is_copy(p) }, (Some(n), Some(of)) => Claim::GetsResult { what: x.clone(), noun: n.clone(), of }, _ => Claim::GetsNew { what: x.clone(), noun: noun.clone() } });
        // 23
        if *reassign { out.extend(self.old_value(e, p)); }
        // 15
        let holds = self.targets(p, self.behind(e), e.row);
        if let Some(b) = self.borrows(p, &holds, self.behind(e), e.row) {
            let sure = b.open.is_empty();
            let many = if sure { b.sure.len() > 1 } else { b.sure.len() + b.open.len() > 1 };
            out.push(Claim::ItBorrows { borrows: b, sure, many, who: x.clone() });
        } else if self.has_lifetime(p) && !holds.is_empty() { refuse(e, "what the new value borrows has too many ways"); }
        out
    }
    /// The borrow that `p` gets on this row, made on it.
    fn lent_here(&self, e: &Event<'_>, p: &PlaceId) -> bool {
        // (Where only a match hands it on, the test has borrowed it: the variable tells its own.)
        self.events_in(e.row).iter().any(|b| b.row == e.row && !(matches!(b.ev.fact, Fact::Borrow { .. }) && self.lends(b).iter().any(|c| matches!(c, Claim::IfMatches { .. }))) && self.can_reach(b.ev.occurrence.at, e.ev.occurrence.at) && matches!(&b.ev.fact, Fact::Borrow { loan, .. } if self.loan(*loan).is_some_and(|l| !self.looped(l) && self.keeper(l).is_some_and(|k| p.contains(&k) || k.contains(p))
            && (self.copied(l).is_none() || matches!(&b.ev.dest, Some(FactDest::Place(q)) if p.contains(q) || q.contains(p))))))
    }
    /// The call a value comes from, by its name in the source.
    fn comes_from(&self, p: &PlaceId, at: Location, from: &str) -> Option<String> {
        let f = from.strip_suffix("()").filter(|n| !n.starts_with('<') && !n.is_empty())?;
        let who = self.callee(from, at)?;
        if who.ends_with(" operator") { return Some(who); }
        // (Only if the call's result is this value itself, not a part of it.)
        let own = matches!(&self.body[at.block].terminator().kind, rustc_middle::mir::TerminatorKind::Call { destination, .. } if at == self.body.terminator_loc(at.block) && PlaceId::new(self.tcx, *destination) == *p);
        (own && self.called(f, at).is_some() && who != "the ?").then(|| self.function(f))
    }
    /// 23: what becomes of the value that was there.
    fn old_value(&self, e: &Event<'_>, p: &PlaceId) -> Option<Claim> {
        if !self.needs_drop(p) { return None; }
        let at = e.ev.occurrence.at;
        let d = self.events_in(e.row).iter().find(|d| d.row == e.row && matches!(d.ev.fact, Fact::Drop { at_reassign: true, .. }) && d.ev.place.as_ref() == Some(p) && self.can_reach(d.ev.occurrence.at, at));
        let left: Vec<ToDrop> = d.and_then(|d| self.to_drop(p, d.ev.occurrence.at, None, d.row)).map(|t| t.any().into_iter().map(|w| w.0).collect()).unwrap_or_default();
        let has = |x: ToDrop| left.contains(&x);
        if left.iter().all(|x| *x == ToDrop::Nothing) || self.bare_before(p, at) {
            return match self.content(p, (at, None), e.row) { Some(Told::One(Content::Moved(r))) if r != e.row => Some(Claim::Old(OldOne::MovedOut { line: self.line(r) })), _ => None };
        }
        if !has(ToDrop::Rest) && matches!(d.map(|d| &d.ev.fact), Some(Fact::Drop { how: crate::facts::DropHow::Drops, .. })) { return Some(Claim::Old(OldOne::Dropped)); }
        Some(Claim::Old(if has(ToDrop::Rest) || has(ToDrop::Perhaps) { if has(ToDrop::Nothing) || has(ToDrop::Perhaps) { OldOne::IfAny } else { OldOne::Rest } } else if has(ToDrop::Nothing) { OldOne::IfAny } else { OldOne::Dropped }))
    }

    // ---- a value goes: 10, 11, 12, 19 -----------------------------------

    fn goes_out(&self, e: &Event<'_>, p: &PlaceId) -> Vec<Claim> {
        let at = e.ev.occurrence.at;
        // (What `?` unwraps is told where it arrives.)
        if self.unwrapped(e.ev, p).is_some() { return vec![]; }
        match &e.ev.fact {
            Fact::Move { path, to, .. } => {
                let x = self.place(Some(p), path, at);
                let to = self.where_to(e, to, &x);
                let same = self.events_in(e.row).iter().any(|i| matches!(i.ev.fact, Fact::Init { .. }) && i.ev.place.as_ref().is_some_and(|q| q == p || q.contains(p)) && i.row == e.row && i.order > e.order);
                let last = matches!(to, Goal::Caller(_) | Goal::ClosureForCaller(_));
                let whole = !p.projection.is_empty();
                let after = (!same && !last && self.facts.bindings.locals.contains_key(&p.local)).then(|| Claim::CantUseAfter { what: if whole { self.root(p) } else { x.clone() }, whole, until_new: !whole && self.refilled(e, p) });
                std::iter::once(Claim::Moves { what: x, to }).chain(after).collect()
            }
            Fact::Copy { path, to, .. } => {
                let elsewhere = matches!(&e.ev.dest, Some(FactDest::Place(q)) if q.local != p.local);
                // (`x += 1` reads and writes x: the write tells it.)
                if !elsewhere && !matches!(e.ev.dest, Some(FactDest::Call(_) | FactDest::ClosureCall(_))) && self.events_in(e.row).iter().any(|i| i.row == e.row && i.order > e.order && i.ev.place == e.ev.place && matches!(i.ev.fact, Fact::Init { reassign: true, .. })) { return vec![]; }
                let what = self.place(Some(p), path, at);
                let caller = self.caller();
                vec![match self.where_to(e, to, &what) {
                    into @ (Goal::Closure(_) | Goal::ClosureFor(_) | Goal::ClosureForCaller(_)) => Claim::CopiedIntoClosure { what, to: into },
                    Goal::Place(t) => Claim::CopiedTo { what, to: t, into: false },
                    Goal::Call(f) if f == "the indexing" => Claim::Reads { what, only: false, also: false },
                    Goal::Call(f) => Claim::CopiedTo { what, to: f.into(), into: true },
                    Goal::Drop | Goal::DropHere => Claim::CopiedTo { what, to: "drop".into(), into: true },
                    // 16: a reference takes its borrow along.
                    Goal::Caller(_) if self.is_ref(p) => { let root = self.behind_it(&self.root(p), p); return vec![Claim::CopiedToCaller { caller: caller.clone(), what, into: false }, Claim::ResultBorrows { caller, what: root.clone(), how: self.how_ref(p), root }]; }
                    Goal::Caller(_) => Claim::CopiedToCaller { caller, what, into: false },
                    Goal::New(noun) => Claim::CopiedIntoNew { what, noun },
                    _ => Claim::Reads { what, only: false, also: false },
                }]
            }
            _ => vec![],
        }
    }
    fn how_ref(&self, p: &PlaceId) -> How { if self.ty(p).and_then(|t| t.ref_mutability()).is_some_and(|m| m.is_mut()) { How::Mutable } else { How::Shared } }
    /// Where it goes: to the caller only what the caller gets as it is; a part
    /// of something new into that, by its name.
    fn where_to(&self, e: &Event<'_>, to: &str, x: &Name) -> Goal {
        let at = e.ev.occurrence.at;
        match self.goes(e, to, x) {
            Goal::ValueForCaller(_) | Goal::Building | Goal::ArgumentFor(_) => Goal::New(self.wrap(at).filter(|n| n != "range")),
            Goal::Match => Goal::Match,
            other => other,
        }
    }

    // ---- a mark ---------------------------------------------------------

    fn column_of(&self, p: &PlaceId) -> Name { self.column_as(p, self.facts.column(p).map_or_else(|| self.column_name(p.local).unwrap_or(""), |c| c.name.as_str())) }
    /// It lies behind a reference, one that comes from this step of its place on.
    fn lies_behind(&self, c: &PlaceId, from: usize) -> bool {
        (from..c.projection.len()).any(|i| c.projection[i] == EndProjection::Deref && self.is_ref(&PlaceId { local: c.local, projection: c.projection[..i].to_vec() }))
    }

    /// What an event says on the column of `c`.
    fn says(&self, e: &Event<'_>, c: &PlaceId, rel: Rel, me: &Name) -> Vec<Claim> {
        let Some(p) = e.ev.place.as_ref() else { return if let Fact::Borrow { .. } | Fact::BorrowEnd { .. } = e.ev.fact { self.lends(e) } else { vec![] } };
        if rel == Rel::Whole {
            let whole = self.column_of(p);
            // (Behind a reference: only the reference gets a value, or goes.)
            let behind = self.lies_behind(c, p.projection.len());
            return match &e.ev.fact {
                Fact::Init { .. } if behind => self.arrives(e, p, &whole, false),
                Fact::Move { .. } if behind => self.goes_out(e, p),
                Fact::Init { reassign, .. } => vec![Claim::GetsAsPart { what: me.clone(), new: *reassign, whole }],
                Fact::Copy { .. } | Fact::Repoint { .. } => self.says(e, p, Rel::Is, &whole),
                Fact::Move { .. } => vec![Claim::PartMoves { what: me.clone(), whole }],
                Fact::Borrow { .. } | Fact::BorrowEnd { .. } => self.lends(e),
                _ => vec![],
            };
        }
        match &e.ev.fact {
            Fact::Init { .. } => { let x = self.place(Some(p), "", e.ev.occurrence.at); let x = if rel == Rel::Is { me.clone() } else { x }; let more = if rel == Rel::Is { self.unnamed_into(e.ev.occurrence.at) } else { vec![] }; self.arrives(e, p, &x, false).into_iter().chain(more).collect() }
            Fact::Move { .. } | Fact::Copy { .. } => self.goes_out(e, p),
            // 18: a reference in it points somewhere else now.
            Fact::Repoint { .. } => {
                let lenders = self.targets(p, self.behind(e), e.row);
                match self.behind(e).filter(|_| self.is_ref(p)).and_then(|s| self.aims(p, s, e.row, &lenders)) {
                    Some((to, into)) => vec![Claim::PointsTo { what: if rel == Rel::Is { me.clone() } else { self.place(Some(p), "", e.ev.occurrence.at) }, to: Names::One(to.into_iter().map(|t| t.1).collect()), into }],
                    None => self.borrows(p, &lenders, self.behind(e), e.row).map(|borrows| Claim::HoldsBorrowing { what: me.clone(), owns: self.needs_drop(p), noun: self.noun(p).filter(|n| n != "value"), borrows }).into_iter().collect(),
                }
            }
            Fact::Borrow { .. } => self.lends(e).into_iter().chain(self.goes_in_with(e)).collect(),
            Fact::BorrowEnd { .. } => self.lends(e),
            _ => vec![],
        }
    }
    /// 10 for a value without a name: what a call gives straight into the call
    /// that this borrow is for (`v.push(name.to_string())`).
    fn goes_in_with(&self, e: &Event<'_>) -> Vec<Claim> {
        let Fact::Borrow { loan, .. } = e.ev.fact else { return vec![] };
        self.loan(loan).map(|l| self.passes_through(l).0).unwrap_or_default().first().map(|c| self.unnamed_into(c.0)).unwrap_or_default()
    }
    /// What a call gives straight into this one.
    fn unnamed_into(&self, at: Location) -> Vec<Claim> {
        use rustc_middle::mir::{Operand, TerminatorKind};
        if at != self.body.terminator_loc(at.block) { return vec![]; }
        let (Some(f), TerminatorKind::Call { args, .. }) = (self.written_call(at), &self.body[at.block].terminator().kind) else { return vec![] };
        args.iter().filter_map(|a| {
            let Operand::Move(q) = &a.node else { return None };
            let q = PlaceId::new(self.tcx, *q);
            if self.facts.bindings.locals.contains_key(&q.local) || !self.needs_drop(&q) { return None; }
            // (`.filter(…).collect()`: an iterator handed from step to step is one chain to the reader.)
            if self.ty(&q).and_then(|t| t.ty_adt_def()).is_some_and(|d| self.tcx.def_path_str(d.did()).contains("iter::")) { return None; }
            let of = self.body.basic_blocks.iter_enumerated().filter(|(_, b)| !b.is_cleanup).find_map(|(b, d)| matches!(&d.terminator().kind, TerminatorKind::Call { destination, .. } if PlaceId::new(self.tcx, *destination) == q).then(|| self.written_call(self.body.terminator_loc(b)).or_else(|| self.macro_at(self.body.terminator_loc(b)))).flatten())?;
            Some(Claim::ResultMovesInto { noun: self.noun(&q).unwrap_or_else(|| "value".into()), of: self.function(&of), to: f.as_str().into() })
        }).collect()
    }

    /// A dot: what happens to its variable on its row.
    pub(super) fn dot_text(&self, m: &Mark, events: Vec<(&Event<'_>, Rel)>, column: &Column, line: usize) -> Text {
        let Some(p) = self.which(m, column) else {
            // (A private field: no place of this function is about it alone.)
            let whole = column.label.rsplit_once('.').map(|x| Name::from(x.0)).filter(|_| m.without.contains(&Without::ParameterArrives));
            return whole.map(|whole| Claim::GetsAsPart { what: column.label.as_str().into(), new: false, whole }.into()).into_iter().collect();
        };
        let me = self.column_as(p, self.told(column));
        let given = (1..=self.body.arg_count).contains(&p.local.as_usize());
        let mut out: Text = vec![];
        // 9, 25
        if given && m.without.contains(&Without::ParameterArrives) {
            // (Behind a reference: the caller passes only that one.)
            let own = PlaceId::local(p.local);
            let whole = if p.projection.is_empty() { Some((p, me.clone())) } else if self.lies_behind(p, 0) { Some((&own, self.root(p))) } else { None };
            out.push(if let Some((p, to)) = whole { Claim::Passed { caller: self.caller(), moves: !self.is_ref(p) && self.needs_drop(p), noun: self.noun(p).unwrap_or_else(|| "value".into()), to } }
                else { Claim::GetsAsPart { what: me.clone(), new: false, whole: self.root(p) } }.into());
        }
        // (Who left further up isn't asked at the closing brace.)
        let is_end = |e: &Event<'_>| matches!(e.ev.fact, Fact::Drop { at_reassign: false, .. } | Fact::ScopeEnd { .. });
        let stays = events.iter().any(|(e, _)| is_end(e) && e.row == line && !self.jumped_out(e));
        let (ends, rest): (Vec<_>, Vec<_>) = events.into_iter().partition(|(e, _)| is_end(e));
        let mut rest: Vec<_> = rest.into_iter().filter(|(e, _)| !matches!(e.ev.fact, Fact::TempDrop { .. })).collect();
        // 8: one branch of a `let`'s value. (What the value of all of them borrows is told where the `let` ends.)
        if rest.iter().any(|(e, _)| e.row > line && matches!(e.ev.fact, Fact::Init { .. })) {
            rest.retain(|(e, _)| e.row <= line);
            if rest.is_empty() { out.push(Claim::GetsNew { what: me.clone(), noun: self.noun(p).filter(|n| n != "value") }.into()); }
        }
        let found = rest.iter().map(|(event, rel)| Found { event, claims: self.says(event, p, *rel, &me) }).collect();
        let mut told = self.own_side(self.compose(found, line), m, column, line);
        // (A new borrow or value says that it points somewhere else now.)
        if rest.iter().any(|(e, _)| matches!(e.ev.fact, Fact::Repoint { .. })) && told.iter().any(|s| matches!(s.claim, Claim::BorrowMade { .. } | Claim::ItBorrows { .. } | Claim::SameReference { .. })) { told.retain(|s| !matches!(s.claim, Claim::PointsTo { .. } | Claim::HoldsBorrowing { .. })); }
        if told.is_empty() { told = self.compose(rest.iter().filter_map(|(event, _)| Some(Found { event, claims: { let q = event.ev.place.as_ref().filter(|q| self.is_ref(q))?; self.arrives(event, q, &self.column_of(q), true) } })).collect(), line); }
        out.extend(told);
        // 23 says what the triangle says.
        if ends.is_empty() { for s in out.iter_mut().filter(|s| s.when.is_none()) { if let (Claim::Old(o @ (OldOne::Dropped | OldOne::Rest)), Some(Falls::Sometimes)) = (&mut s.claim, m.falls) { *o = OldOne::IfAny; } } }
        let ends: Vec<&Event<'_>> = ends.into_iter().filter(|(e, _)| !stays || !self.jumped_out(e)).filter(|(e, _)| e.ev.place.as_ref().is_some_and(|q| q == p || q.contains(p))).map(|x| x.0).collect();
        if p.projection.is_empty() {
            if !ends.is_empty() { out.extend(self.over(p, &ends, line, m.falls)); }
            // (No statement ends the scope of a parameter without a destructor, or of a way that leaves.)
            else if self.needs_drop(p) && (m.without.contains(&Without::PathEnds) || m.without.contains(&Without::Tick)) && self.jumps_out(p, line) && (m.without.contains(&Without::ScopeEnds) || m.without.contains(&Without::PathEnds) || m.without.contains(&Without::Tick)) && !out.iter().any(|s| matches!(s.claim, Claim::Moves { .. } | Claim::CopiedToCaller { .. })) { out.extend(self.leaves_here(m, p, &me, line)); }
        } else if !ends.is_empty() { out.extend(self.part_over(p, &me, self.root(p), &ends, line, m.falls)); }
        // 28
        if m.without.contains(&Without::NeverReturns) { out.push(Claim::PathEnds.into()); }
        // (`Some(next) = &x.next`: one borrow, though rustc makes the reference in two steps.)
        let holder = |s: &Sentence| match &s.claim { Claim::BorrowMade { by: By::Holder(h), .. } => Some(h.clone()), _ => None };
        let first: Vec<Name> = out.iter().filter(|s| s.when.is_none()).filter_map(holder).collect();
        let kept = out.iter().any(|s| matches!(s.claim, Claim::IfMatches { .. }));
        out.retain(|s| s.when.is_none() || holder(s).is_none_or(|h| !first.contains(&h) && !kept));
        // 19: only where nothing else is said.
        if out.iter().any(|s| !matches!(s.claim, Claim::Reads { .. })) { out.retain(|s| !matches!(s.claim, Claim::Reads { .. })); }
        out
    }
    /// 21 without a statement of its own.
    fn leaves_here(&self, m: &Mark, p: &PlaceId, me: &Name, line: usize) -> Option<Sentence> {
        // (A function that never comes back ends no scope.)
        if !self.returns(rustc_middle::mir::START_BLOCK.start_location()) { return None; }
        let claim = Claim::OutOfScope { what: me.clone() };
        let part = m.without.contains(&Without::Tick) || m.without.contains(&Without::PathEnds);
        if !part { return Some(claim.into()); }
        // (Its line can end where nothing needs it any more: that ends no scope.)
        if !self.jumps_out(p, line) && !self.tries_on(line) { return None; }
        if self.always_jumps(p, line) { return Some(claim.into()); }
        if let Some(when) = self.who_leaves(p, line) { return Some(Sentence { when: Some(when), claim }); }
        // (All that comes to this line leaves.)
        Some(if self.all_leave(p, line) { claim.into() } else { Claim::May(Box::new(claim)).into() })
    }
    /// A `return`, `break` or `continue` on this row leaves the variable's scope.
    fn jumps_out(&self, p: &PlaceId, row: usize) -> bool { !self.jumps(p, row).is_empty() }
    /// The same, and nothing on this row decides whether it comes to that: whoever
    /// gets to the line leaves.
    fn always_jumps(&self, p: &PlaceId, row: usize) -> bool {
        use crate::row_space::RowOf;
        use rustc_hir::{ExprKind, LoopSource, Node};
        self.jumps(p, row).iter().any(|id| !self.tcx.hir_parent_iter(*id).any(|(_, n)| {
            let begins = |s: rustc_span::Span| self.tcx.row_of(s.source_callsite()).0 == row;
            match n {
                Node::Expr(e) => begins(e.span) && matches!(e.kind, ExprKind::If(..) | ExprKind::Match(..) | ExprKind::Loop(_, _, LoopSource::While | LoopSource::ForLoop, _)),
                Node::Arm(a) => begins(a.span) && a.guard.is_some(),
                Node::LetStmt(l) => begins(l.span) && l.els.is_some(),
                _ => false,
            }
        }))
    }
    fn jumps(&self, p: &PlaceId, row: usize) -> Vec<rustc_hir::HirId> {
        use crate::row_space::RowOf;
        use rustc_hir::{intravisit::Visitor, Expr, ExprKind};
        struct Out<'t> { tcx: rustc_middle::ty::TyCtxt<'t>, row: usize, own: Option<rustc_span::Span>, found: Vec<rustc_hir::HirId> }
        impl<'t> Visitor<'t> for Out<'t> {
            fn visit_expr(&mut self, e: &'t Expr<'t>) {
                let on = self.tcx.row_of(e.span.source_callsite()).0 == self.row || self.tcx.end_row_of(e.span.source_callsite()).0 == self.row;
                let target = |d: rustc_hir::Destination| d.target_id.ok().map(|id| self.tcx.hir_span(id));
                if on && match e.kind {
                    ExprKind::Ret(_) => true,
                    ExprKind::Break(d, _) | ExprKind::Continue(d) => self.own.zip(target(d)).is_some_and(|(own, at)| at.contains(own)),
                    _ => false,
                } && !e.span.is_desugaring(rustc_span::DesugaringKind::QuestionMark) { self.found.push(e.hir_id); }
                if !matches!(e.kind, ExprKind::Closure(_)) { rustc_hir::intravisit::walk_expr(self, e); }
            }
        }
        let Some(id) = self.facts.def_id.as_local().and_then(|d| self.tcx.hir_maybe_body_owned_by(d)) else { return vec![] };
        let mut out = Out { tcx: self.tcx, row, own: self.declared.get(&p.local).map(|h| self.tcx.hir_span(*h)), found: vec![] };
        out.visit_expr(id.value);
        out.found
    }
    /// From no point of this row a way leads on in the variable's scope.
    fn all_leave(&self, p: &PlaceId, row: usize) -> bool {
        let last = self.scope_rows(p.local).map_or(self.facts.last_line, |r| r.1);
        let above: Vec<_> = self.points.range(..row).flat_map(|r| r.1).map(|l| (*l, None)).collect();
        let below: Vec<Location> = self.points.range(row + 1..last).flat_map(|r| r.1).copied().collect();
        self.points.get(&row).into_iter().flatten().all(|l| !below.iter().any(|b| self.slips(*l, *b, &above)))
    }

    /// 13 for a value without a name: the call on this row that borrows it
    /// (`text.push_str(&area.to_string())`), through the steps nobody wrote.
    fn lent_temporary(&self, p: &PlaceId, row: usize) -> Option<Claim> {
        use rustc_middle::mir::{BorrowKind, Rvalue, StatementKind, TerminatorKind};
        let (from, how, mut has) = self.body.basic_blocks.iter_enumerated().filter(|(_, d)| !d.is_cleanup).find_map(|(b, d)| d.statements.iter().enumerate().find_map(|(i, s)| match &s.kind {
            StatementKind::Assign(a) => match &a.1 {
                Rvalue::Ref(_, k, q) if q.as_local() == Some(p.local) && !matches!(k, BorrowKind::Fake(_)) && self.row_at(Location { block: b, statement_index: i }) == row => Some((b, if matches!(k, BorrowKind::Mut { .. }) { How::Mutable } else { How::Shared }, BTreeSet::from([a.0.as_local()?]))),
                _ => None,
            },
            _ => None,
        }))?;
        let mut b = from;
        for _ in 0..12 {
            for s in &self.body[b].statements { if let StatementKind::Assign(a) = &s.kind {
                let takes = match &a.1 { Rvalue::Ref(_, _, q) => has.contains(&q.local), Rvalue::Use(o, ..) | Rvalue::Cast(_, o, _) => o.place().is_some_and(|q| has.contains(&q.local)), _ => false };
                if let (true, Some(to)) = (takes, a.0.as_local()) { if self.facts.bindings.locals.contains_key(&to) { return None; } has.insert(to); }
            } }
            let at = self.body.terminator_loc(b);
            if let TerminatorKind::Call { args, destination, func, .. } = &self.body[b].terminator().kind {
                if args.iter().any(|a| a.node.place().is_some_and(|q| has.contains(&q.local))) {
                    // (`deref` the compiler wrote: its place in the source is the value itself.)
                    let hidden = func.const_fn_def().is_some_and(|(d, _)| matches!(self.tcx.item_name(d).as_str(), "deref" | "deref_mut"));
                    if let Some(f) = self.written_call(at).filter(|_| !hidden) {
                        // (Its result keeps the borrow: who has that, the other marks say.)
                        let then = if self.gives_reference(at) { Then::Made } else { Then::OnlyHere };
                        return Some(Claim::BorrowMade { by: By::Call(self.function(&f)), what: Name::of(p, format!("the temporary {}", self.noun(p).unwrap_or_else(|| "value".into()))), how, then });
                    }
                    if let Some(to) = destination.as_local() { has.insert(to); }
                }
            }
            let [next] = self.ways_on(b)[..] else { return None };
            b = next;
        }
        None
    }

    /// The temporaries whose drop a dot stands for. 22
    pub(super) fn temporary_text(&self, events: &[&Event<'_>], column: &Column, line: usize, triangle: Option<Falls>) -> Text {
        let mut out: Text = vec![];
        // 13: a call borrows it.
        for p in column.places.iter().filter(|p| p.projection.is_empty()) { out.extend(self.lent_temporary(p, line).map(Sentence::from)); }
        // (All ends of one temporary at once: on every way over the line it is one sentence.)
        let mut own: Vec<(&PlaceId, Vec<&Event<'_>>)> = vec![];
        for e in events { if let Fact::TempDrop { place, .. } = &e.ev.fact { match own.iter_mut().find(|o| o.0 == place) { Some(o) => o.1.push(*e), None => own.push((place, vec![*e])) } } }
        for (place, ends) in own {
            let noun = self.noun(place).filter(|n| !matches!(n.as_str(), "array" | "closure")).unwrap_or_else(|| "value".into());
            let all = if ends.len() > 1 && self.ways_of(&ends, line) == Ways::All { vec![ends] } else { ends.into_iter().map(|e| vec![e]).collect() };
            for hits in all {
                let left: BTreeSet<ToDrop> = hits.iter().filter_map(|e| self.to_drop(place, e.ev.occurrence.at, e.ev.occurrence.exit, e.row)).flat_map(|t| t.any().into_iter().map(|w| w.0).collect::<Vec<_>>()).collect();
                let made = hits.iter().all(|e| matches!(self.made(place.local, self.point(e.ev).0, e.row), None | Some(Told::One(true))));
                let some = !made || left.contains(&ToDrop::Nothing) && left.len() > 1 || left.contains(&ToDrop::Perhaps);
                let ways = self.ways_of(&hits, line);
                let some = match triangle.filter(|_| ways == Ways::All) { Some(Falls::Always) => false, Some(Falls::Sometimes) => true, _ => some || left == BTreeSet::from([ToDrop::Nothing]) };
                let sure = Claim::TemporaryDropped { noun: noun.clone(), rest: left.contains(&ToDrop::Rest), when: None };
                let perhaps = Claim::TemporaryLeft { noun: noun.clone() };
                let s: Sentence = match ways { Ways::Never => continue, Ways::May => perhaps.into(), _ if some => perhaps.into(), Ways::All => sure.into(), Ways::On(when) => Sentence { when: Some(when), claim: sure } };
                if !out.contains(&s) { out.push(s); }
            }
        }
        // (It is borrowed, or holds a borrow.)
        if out.is_empty() { out = self.compose(events.iter().map(|event| Found { event, claims: match &event.ev.fact { Fact::Move { .. } | Fact::Copy { .. } => event.ev.place.as_ref().map(|p| self.goes_out(event, p).into_iter().take(1).collect()).unwrap_or_default(), _ => self.lends(event) } }).collect(), line); }
        out
    }

    /// An arrow or a sign: the events it stands for, one sentence.
    pub(super) fn arrow_text(&self, m: &Mark, found: Vec<&Event<'_>>, line: usize) -> Text {
        let (from, to) = (m.on.as_ref().and_then(End::column), m.to.as_ref().and_then(End::column));
        let ends: Vec<&PlaceId> = [from, to].into_iter().flatten().filter_map(|c| self.which(m, c)).collect();
        let row = found.first().map(|e| e.row);
        // (Several rows: each has its own arrow, or it is told where the arrow lies.)
        let found: Vec<&Event<'_>> = found.into_iter().filter(|e| Some(e.row) == row).collect();
        let row = row.unwrap_or(line);
        let mut all: Vec<Found<'_>> = vec![];
        for e in found {
            let c = ends.iter().find(|c| e.ev.place.as_ref().is_some_and(|p| p.local == c.local)).copied();
            let claims = match (&e.ev.fact, c) {
                (Fact::Borrow { loan, .. }, _) if e.row < line && m.kind == MarkKind::Arrow => self.borrow_for(e, *loan, line, to.and_then(|c| self.which(m, c)).map(|p| p.local)).unwrap_or_default(),
                (Fact::Borrow { .. }, _) => self.lends(e),
                // (Also of a borrow that is told with its call: the arrow shows its end.)
                (Fact::BorrowEnd { loan, .. }, _) => { let said = self.lends(e); if !said.is_empty() { said } else { self.loan(*loan).filter(|l| l.lender_place.is_some()).map(|l| Claim::BorrowEnds { why: None, how: if l.kind == crate::facts::FactBorrowKind::Shared { How::Shared } else { How::Mutable }, of: vec![self.place(l.lender_place.as_ref(), &l.lender, l.issue.unwrap_or(e.ev.occurrence.at))], line: None }).into_iter().collect() } }
                (_, Some(c)) => { let c = c.clone(); let me = self.column_as(&c, ends_label(self, m, &c)); let rel = self.rel(std::slice::from_ref(&c), e.ev.place.as_ref().unwrap_or(&c)).unwrap_or(Rel::Is); self.says(e, &c, rel, &me) }
                (_, None) => e.ev.place.as_ref().map(|p| { let me = self.place(Some(p), "", e.ev.occurrence.at); self.says(e, p, Rel::Is, &me) }).unwrap_or_default(),
            };
            if super::why() && claims.is_empty() { eprintln!("ACCOUNT arrow silent {:?} {row} {:?} {:?}", ends, crate::facts::effects::EffectKind::of(&e.ev.fact), e.ev.occurrence); }
            all.push(Found { event: e, claims });
        }
        // (A copy or a move is told once, not by both of its ends.)
        let mut text = self.compose(all, row);
        if text.iter().any(|s| goes(&s.claim)) { text.retain(|s| goes(&s.claim)); }
        if text.iter().any(|s| !matches!(s.claim, Claim::Reads { .. })) { text.retain(|s| !matches!(s.claim, Claim::Reads { .. })); }
        // (An arrow into a call shows a copy going there: `v[i]`.)
        if let Some(End::Function(f)) = &m.to { for s in &mut text { if let Claim::Reads { what, .. } = &s.claim { s.claim = Claim::CopiedTo { what: what.clone(), to: if matches!(f.as_str(), "index" | "index_mut") { "the indexing".into() } else { f.as_str().into() }, into: true }; } } }
        if row == line || text.is_empty() || !text.iter().all(|s| s.claim.is_done() || matches!(s.claim, Claim::CantUseAfter { .. } | Claim::Old(_) | Claim::ItBorrows { .. })) { return text; }
        let Some(l) = self.line(row) else { return text };
        text.into_iter().filter(|s| !matches!(s.claim, Claim::CantUseAfter { .. })).map(|s| {
            Sentence { when: Some(Case::on_line(l, s.when.as_ref())), claim: s.claim.unpointed() }
        }).collect()
    }
    /// The event between an arrow's two ends, where it names none.
    pub(super) fn between_ends(&self, m: &Mark) -> Vec<&Event<'_>> {
        let ((Some(from), Some(to)), Some((a, b))) = ((m.on.as_ref().and_then(End::column).and_then(|c| self.which(m, c)), m.to.as_ref().and_then(End::column).and_then(|c| self.which(m, c))), m.rows) else { return vec![] };
        let near = |e: &&Event<'_>| (a.0..=b.0).contains(&e.row);
        let hit = |e: &&Event<'_>| match &e.ev.fact {
            Fact::Move { .. } | Fact::Copy { .. } => e.ev.place.as_ref().is_some_and(|p| p.local == from.local) && matches!(&e.ev.dest, Some(FactDest::Place(q) | FactDest::ClosurePlace(q)) if q.local == to.local),
            Fact::Borrow { loan, .. } => self.loan(*loan).is_some_and(|l| l.lender_place.as_ref().is_some_and(|p| p.local == from.local) && self.keeper(l).is_some_and(|k| k.local == to.local)),
            Fact::BorrowEnd { loan, .. } => self.loan(*loan).is_some_and(|l| l.lender_place.as_ref().is_some_and(|p| p.local == to.local) && (e.ev.loan_holders.iter().any(|h| h.local == from.local) || self.keeper(l).is_some_and(|k| k.local == from.local) || self.ending_holder(e, l) == Some(from.local))),
            _ => false,
        };
        self.events.iter().filter(near).filter(hit).collect()
    }
    /// What calls on this row give straight into the value that the caller gets.
    pub(super) fn unnamed_into_result(&self, row: usize) -> Vec<Claim> {
        use rustc_middle::mir::{Local, Operand, Rvalue, StatementKind, TerminatorKind, RETURN_PLACE};
        let goes = |from: Local| {
            let (mut has, mut grown) = (BTreeSet::from([from]), true);
            while grown {
                grown = false;
                for s in self.body.basic_blocks.iter().filter(|b| !b.is_cleanup).flat_map(|b| &b.statements) {
                    let StatementKind::Assign(a) = &s.kind else { continue };
                    let ops: Vec<&Operand<'_>> = match &a.1 { Rvalue::Use(o, ..) => vec![o], Rvalue::Aggregate(_, o) => o.iter().collect(), _ => vec![] };
                    if ops.iter().any(|o| matches!(o, Operand::Move(p) if p.as_local().is_some_and(|l| has.contains(&l)))) { let Some(to) = a.0.as_local().filter(|l| !self.facts.bindings.locals.contains_key(l)) else { continue }; grown |= has.insert(to); }
                }
            }
            has.contains(&RETURN_PLACE)
        };
        self.body.basic_blocks.iter_enumerated().filter(|(_, d)| !d.is_cleanup).filter_map(|(b, d)| {
            let at = self.body.terminator_loc(b);
            let TerminatorKind::Call { destination, .. } = &d.terminator().kind else { return None };
            let to = destination.as_local().filter(|l| *l != RETURN_PLACE && !self.facts.bindings.locals.contains_key(l) && self.row_at(at) == row && self.needs_drop(&PlaceId::local(*l)))?;
            let of = self.written_call(at).or_else(|| self.macro_at(at))?;
            goes(to).then(|| Claim::ResultMovesInto { noun: self.noun(&PlaceId::local(to)).unwrap_or_else(|| "value".into()), of: self.function(&of), to: format!("what {} gets", self.caller()).into() })
        }).collect()
    }
    /// The arrow starts at a closure or a function in a variable.
    fn is_called(&self, m: &Mark) -> bool {
        m.on.as_ref().and_then(End::column).is_some_and(|c| c.label.starts_with("closure") || self.which(m, c).and_then(|p| self.ty(p)).is_some_and(|t| matches!(t.kind(), rustc_middle::ty::TyKind::Closure(..) | rustc_middle::ty::TyKind::FnDef(..) | rustc_middle::ty::TyKind::FnPtr(..) | rustc_middle::ty::TyKind::Param(_))))
    }
    /// 26, 28, 8: an arrow or a sign without an event.
    pub(super) fn result_text(&self, m: &Mark, line: usize) -> Option<Claim> {
        use rustc_middle::mir::RETURN_PLACE;
        let caller = self.caller();
        let gets = |p: PlaceId| Claim::CallerGetsThis { caller: caller.clone(), noun: self.noun(&p).filter(|n| n != "value") };
        let of = match m.on.as_ref()? {
            End::Returned => return Some(gets(PlaceId::local(RETURN_PLACE))),
            End::Caller => { let c = m.to.as_ref().and_then(End::column)?; let p = self.which(m, c)?; return Some(Claim::Passed { caller, moves: !self.is_ref(p) && self.needs_drop(p), noun: self.noun(p).unwrap_or_else(|| "value".into()), to: self.column_as(p, self.told(c)) }); }
            End::Function(f) => f.as_str(),
            // (A value without a name goes on.)
            End::Column(c) if c.label.starts_with('(') => {
                let noun = |p: &PlaceId| self.noun(p).filter(|n| n != "value");
                return match m.to.as_ref()? {
                    End::Function(f) => Some(Claim::Moves { what: format!("the temporary {}", noun(self.which(m, c)?).unwrap_or_else(|| "value".into())).into(), to: Goal::Call(f.clone()) }),
                    End::Column(to) => { let p = self.which(m, to)?; Some(Claim::GetsNew { what: self.column_as(p, self.told(to)), noun: noun(p) }) }
                    End::Caller => Some(gets(PlaceId::local(RETURN_PLACE))),
                    _ => None,
                };
            }
            // (A guard hands on what its pattern found.)
            End::Column(c) if matches!(m.to, Some(End::Function(_))) => { let (p, Some(End::Function(f))) = (self.which(m, c)?, m.to.as_ref()) else { return None }; return self.is_copy(p).then(|| Claim::CopiedTo { what: self.column_as(p, self.told(c)), to: f.as_str().into(), into: true }); }
            End::Column(c) => self.told(c),
            _ => return None,
        };
        let made = || self.points.get(&line).into_iter().flatten().copied().chain(self.body.basic_blocks.indices().map(|b| self.body.terminator_loc(b)).filter(|l| self.row_at(*l) == line)).find_map(|l| {
            let rustc_middle::mir::TerminatorKind::Call { destination, .. } = &self.body[l.block].terminator().kind else { return None };
            let l = self.body.terminator_loc(l.block);
            self.written_call(l).is_some_and(|w| w == of || w.rsplit("::").next() == of.rsplit("::").next()).then(|| PlaceId::new(self.tcx, *destination))
        });
        match m.to.as_ref()? {
            End::Caller => Some(match made() { Some(p) if p.local != RETURN_PLACE && self.needs_drop(&p) => Claim::ResultMovesInto { noun: self.noun(&p).unwrap_or_else(|| "value".into()), of: self.function(of), to: format!("what {caller} gets").into() }, _ => gets(PlaceId::local(RETURN_PLACE)) }),
            End::Column(c) if c.label.starts_with('(') => Some(Claim::ResultIsTemporary { of: self.function(of), noun: made().and_then(|p| self.noun(&p)).filter(|n| n != "value") }),
            End::Column(c) => { let p = self.which(m, c)?; made().or(matches!(m.on, Some(End::Function(_))).then(|| p.clone())).or(self.is_called(m).then(|| p.clone()))?; Some(Claim::GetsNew { what: self.column_as(p, self.told(c)), noun: self.noun(p).filter(|n| n != "value") }) }
            _ => None,
        }
    }

    /// 3, 4, 5, 27: a dot at which nothing happens to the variable: its line
    /// changes there, or its ways part. `below`: what its lines say from here on.
    pub(super) fn quiet_text(&self, m: &Mark, column: &Column, above: &[(&Mark, &Text)], below: &[(&Mark, &Text)]) -> Text {
        let Some(p) = self.which(m, column) else { return vec![] };
        let shown = |l: &Mark| l.state.map(|s| s.shows);
        let row = m.rows.map_or(0, |r| r.0.0);
        let parts = self.points.get(&row).into_iter().flatten().any(|l| *l == self.body.terminator_loc(l.block) && self.ways_on(l.block).len() > 1);
        if m.without.contains(&Without::Tested) && !parts { return vec![Claim::Reads { what: self.column_as(p, self.told(column)), only: false, also: false }.into()]; }
        // (Lent so far, and free on one of the ways on: that is what the fork changes.)
        let was = above.iter().find_map(|(l, _)| match shown(l) { Some(Shows::Lent) => Some(How::Mutable), Some(Shows::ReadOnly) => Some(How::Shared), _ => None });
        if let (true, Some(how), true) = (below.len() > 1, was, below.iter().any(|(l, _)| shown(l) == Some(Shows::All))) { return vec![Claim::MayEnd { how, of: vec![self.column_as(p, self.told(column))] }.into()]; }
        let hidden = self.told(column).starts_with('(');
        if hidden && below.is_empty() && (m.without.contains(&Without::PathEnds) || m.without.contains(&Without::NeverReturns)) { return vec![Claim::PathEnds.into()]; }
        let apart = below.iter().filter(|(l, _)| l.state.is_some_and(|s| !s.waits)).count() > 1;
        if (parts || apart || hidden && below.len() > 1) && (below.len() > 1 || m.without.contains(&Without::Tested)) { return vec![Claim::PathsPart { what: self.column_as(p, self.told(column)) }.into()]; }
        let below: Vec<_> = if below.len() > 1 { below.iter().filter(|(l, _)| l.state.is_some_and(|s| !s.waits)).copied().collect() } else { below.to_vec() };
        let [(line, now)] = &below[..] else {
            if self.points.get(&row).is_some_and(|l| !l.is_empty() && l.iter().all(|l| self.no_way_back(*l))) { return vec![Claim::PathEnds.into()]; }
            // (A parameter stays until the function ends, though nothing needs it any more.)
            let last = { use crate::row_space::RowOf; self.tcx.end_row_of(self.body.span.source_callsite()).0 };
            let given = (1..=self.body.arg_count).contains(&p.local.as_usize()) && p.projection.is_empty();
            if hidden { return above.first().map(|(_, t)| t.iter().filter(|s| s.claim != Claim::OtherPathBeside).cloned().collect()).unwrap_or_default(); }
            let _ = (given, last);
            return vec![];
        };
        // (Only what limits it, or takes it away: that it is there says its line.)
        let free = || m.asked.as_ref().is_none_or(|a| { let at = self.cut_point(a.at); !self.loans_from(Some(p.local)).any(|l| self.is_tracked(l.loan) && self.in_force(l.loan, at)) });
        if matches!(shown(line), Some(Shows::All)) && above.iter().any(|(l, _)| matches!(shown(l), Some(Shows::Lent | Shows::ReadOnly))) && !free() {
            let how = if above.iter().any(|(l, _)| shown(l) == Some(Shows::Lent)) { How::Mutable } else { How::Shared };
            return vec![Claim::MayEnd { how, of: vec![self.column_as(p, self.told(column))] }.into()];
        }
        if matches!(shown(line), Some(Shows::All)) && above.iter().any(|(l, _)| matches!(shown(l), Some(Shows::Lent | Shows::ReadOnly))) { return vec![Claim::NotBorrowedAfter { of: vec![self.column_as(p, self.told(column))] }.into()]; }
        let limits = |c: &Claim| matches!(c, Claim::Borrowed { .. } | Claim::Restricted { .. } | Claim::MayLack { .. } | Claim::MovedOut { .. } | Claim::PartsMovedOut { .. } | Claim::StillUsable { .. } | Claim::CantUse { .. } | Claim::Barred { .. } | Claim::NoValue { .. } | Claim::DeadCodeCounts { .. } | Claim::StaysBorrowed { .. });
        let differs = above.iter().any(|(l, _)| shown(l) != shown(line));
        // (A long `let` ends here. That the variable gets a value says the arm that made it: here it is what it is.)
        if differs && matches!(shown(line), Some(Shows::All)) && self.let_ends(p.local) == Some(row) { return now.to_vec(); }
        // (Its line begins here without an event: what it is.)
        if above.is_empty() { return now.to_vec(); }
        if !differs && (!now.iter().any(|s| limits(&s.claim)) || above.iter().any(|(_, t)| t == now)) { return vec![]; }
        now.iter().filter(|s| s.claim != Claim::OtherPathBeside).cloned().collect()
    }
}

fn ends_label<'c>(a: &'c Account<'_, '_>, m: &'c Mark, p: &PlaceId) -> &'c str {
    [m.on.as_ref(), m.to.as_ref()].into_iter().flatten().filter_map(End::column).find(|c| a.which(m, c) == Some(p)).map_or("", |c| a.told(c))
}
/// A value goes from one place to another.
fn goes(c: &Claim) -> bool {
    match c { Claim::May(c) => goes(c), c => matches!(c, Claim::Moves { .. } | Claim::CopiedTo { .. } | Claim::CopiedToCaller { .. } | Claim::CopiedIntoNew { .. } | Claim::CopiedIntoClosure { .. } | Claim::CantUseAfter { .. } | Claim::ResultBorrows { .. } | Claim::PartMoves { .. }) }
}
/// A pattern's variable gets its value from here.
fn binds(c: &Claim) -> bool { matches!(c, Claim::Moves { to: Goal::Place(_), .. } | Claim::CopiedTo { into: false, .. }) }
/// The form of a sentence for ways that have met.
fn may(c: Claim) -> Option<Claim> {
    Some(match c {
        Claim::BorrowEnds { how, of, .. } | Claim::MayEnd { how, of } => Claim::MayEnd { how, of },
        Claim::Old(OldOne::MovedOut { .. }) => return None,
        Claim::Old(OldOne::Dropped) => Claim::Old(OldOne::Then),
        Claim::Old(_) => Claim::Old(OldOne::IfAny),
        c @ (Claim::Reads { .. } | Claim::May(_)) => c,
        c @ (Claim::Moves { .. } | Claim::CopiedTo { .. } | Claim::CopiedToCaller { .. } | Claim::CopiedIntoNew { .. } | Claim::CopiedIntoClosure { .. } | Claim::GetsNew { .. } | Claim::Gets { .. } | Claim::GetsResult { .. } | Claim::GetsAsPart { .. } | Claim::HoldsClosure { .. }
            | Claim::PointsTo { .. } | Claim::Changes { .. } | Claim::ChangesThrough { .. } | Claim::ChangesBehind { .. } | Claim::BorrowMade { .. } | Claim::PartMoves { .. } | Claim::OutOfScope { .. }) => Claim::May(Box::new(c)),
        _ => return None,
    })
}
#[allow(dead_code)]
fn unused(_: Caller, _: Then, _: Until) {}
