//! Arrows and call signs that name no event of their own, or one whose ways
//! have no short name: what a call returns, what goes to the caller, and what
//! the dot at one of their ends already says of the other.
use super::claim::{By, Claim, How, Name, Text, Then};
use super::*;
use crate::facts::marks::{End, Mark, MarkKind};
use crate::facts::effects::EffectKind;
use crate::facts::{Fact, LoanInfo};
use rustc_middle::mir::RETURN_PLACE;

pub(super) fn tell(accounts: &BTreeMap<u32, Account<'_, '_>>, marks: &[Mark], texts: &mut [Text]) {
    for n in 0..marks.len() {
        let m = &marks[n];
        if !matches!(m.kind, MarkKind::Arrow | MarkKind::Call) || !texts[n].is_empty() { continue; }
        let Some((row, last)) = m.rows else { continue };
        let owner = m.body.and_then(|b| accounts.get(&b)).or_else(|| accounts.values().filter(|a| (a.facts.first_line..=a.facts.last_line).contains(&row.0)).min_by_key(|a| a.facts.last_line - a.facts.first_line));
        let Some(a) = owner else { continue };
        if let Some(claim) = a.result(m) {
            // (A `?` hands on what went wrong, and only then.)
            let when = (m.on == Some(End::Returned) && a.only_fails(row.0)).then(|| super::ways::Case("When ? returns early, ".into()));
            texts[n] = vec![super::claim::Sentence { when, claim }];
            continue;
        }
        // The dot at one end speaks of the other end.
        let ends = [m.on.as_ref(), m.to.as_ref()].map(|e| e.and_then(End::column));
        let to = ends[1].and_then(|c| Some(a.column_as(a.which(m, c)?, a.told(c)).text));
        let other = match (&m.to, &to) { (Some(End::Caller), _) => Other::Caller, (_, Some(to)) if ends[0].is_some() => Other::Column(to), _ => Other::Any };
        let at_an_end = |i: &usize| marks[*i].kind == MarkKind::Dot && marks[*i].rows.is_some_and(|r| r.0 == row || r.0 == last) && ends.iter().flatten().any(|e| marks[*i].column() == Some(e));
        // (The borrow of another place than the one it starts from is another arrow's.)
        let is = |p: &PlaceId, e: Option<&crate::facts::marks::Column>| e.is_some_and(|c| c.places.iter().any(|q| q.local == p.local));
        let of_it = |c: &Claim| match c { Claim::BorrowMade { what, .. } if ends[0].is_some_and(|e| !e.places.is_empty()) => what.place.as_ref().is_none_or(|p| is(p, ends[0]) || !is(p, ends[1]) && p.projection.contains(&crate::facts::EndProjection::Deref)), _ => true };
        let said = |other: &Other<'_>| (0..marks.len()).filter(at_an_end).map(|i| texts[i].iter().filter(|s| other.is_in(&s.claim) && of_it(&s.claim)).cloned().collect::<Text>()).find(|t| !t.is_empty());
        let said = said(&other).or_else(|| Some(vec![a.back_to_lender(m, row.0)?])).or_else(|| said(&Other::Any)).or_else(|| Some(vec![a.passes_on(m)?.into()])).unwrap_or_default();
        // (Of the borrows that end only the one of the variable it leads to.)
        texts[n] = said.into_iter().map(|mut s| {
            if let (Claim::BorrowEnds { of, .. } | Claim::NotBorrowedAfter { of } | Claim::MayEnd { of, .. }, Some(to)) = (&mut s.claim, ends[1]) {
                let its: Vec<Name> = of.iter().filter(|o| o.place.as_ref().is_some_and(|p| to.places.iter().any(|q| q.local == p.local))).cloned().collect();
                if !its.is_empty() { *of = its; }
            }
            s
        }).collect();
    }
}

enum Other<'a> { Caller, Column(&'a str), Any }
impl Other<'_> {
    fn is_in(&self, claim: &Claim) -> bool {
        match self {
            Other::Caller => matches!(claim, Claim::CallerGetsFrom { .. } | Claim::CallerGetsRef { .. } | Claim::CallerGetsResult { .. } | Claim::ResultBorrows { .. } | Claim::ResultInto { .. }
                | Claim::CopiedToCaller { .. } | Claim::CopiedToCallerBorrowed { .. } | Claim::ResultGoesOn { .. } | Claim::ForResult { .. } | Claim::IfReturned { .. } | Claim::Moves { to: super::claim::To::Caller(_) | super::claim::To::ValueForCaller(_), .. }),
            Other::Column(name) => serde_json::to_value(claim).is_ok_and(|v| names(&v, name)),
            Other::Any => matches!(claim, Claim::BorrowMade { .. } | Claim::LoopKeeps { .. } | Claim::Moves { .. } | Claim::CopiedTo { .. } | Claim::CopiedIntoNew { .. } | Claim::Reads { .. }
                | Claim::ForResult { .. } | Claim::ResultBorrows { .. } | Claim::ResultInto { .. } | Claim::CallerGetsFrom { .. } | Claim::GoesAlong { .. } | Claim::Changes { .. }),
        }
    }
}

/// A claim as data names this variable.
fn names(v: &serde_json::Value, name: &str) -> bool {
    match v {
        serde_json::Value::Object(o) => o.get("text").and_then(serde_json::Value::as_str).is_some_and(|t| t.trim_start_matches('*') == name.trim_start_matches('*')) || o.values().any(|v| names(v, name)),
        serde_json::Value::Array(a) => a.iter().any(|v| names(v, name)),
        _ => false,
    }
}

impl Account<'_, '_> {
    /// What this row gives the caller, a `?` gives: no other statement of it does.
    fn only_fails(&self, row: usize) -> bool {
        use crate::row_space::RowOf;
        let on_row = |at: Location| self.tcx.row_of(self.body.source_info(at).span.source_callsite()).0 == row;
        self.body.basic_blocks.iter_enumerated().filter(|(_, b)| !b.is_cleanup).all(|(bb, b)| {
            let built = b.statements.iter().enumerate().any(|(i, s)| matches!(&s.kind, rustc_middle::mir::StatementKind::Assign(a) if a.0.as_local() == Some(RETURN_PLACE)) && on_row(Location { block: bb, statement_index: i }));
            let called = matches!(&b.terminator().kind, rustc_middle::mir::TerminatorKind::Call { destination, .. } if destination.as_local() == Some(RETURN_PLACE)) && on_row(self.body.terminator_loc(bb))
                && !b.terminator().source_info.span.is_desugaring(rustc_span::DesugaringKind::QuestionMark);
            !built && !called
        })
    }

    /// A value that goes from one column to another, without a word on when.
    fn passes_on(&self, m: &Mark) -> Option<Claim> {
        let from = m.on.as_ref()?.column()?;
        let p = self.which(m, from)?;
        if m.kind != MarkKind::Arrow || m.events.iter().any(|e| matches!(e.role, EffectKind::Borrow | EffectKind::BorrowEnd | EffectKind::HoldEnd)) { return None; }
        // (Between two variables: only what surely goes from one to the other.)
        let row = m.rows?.0.0;
        let to = match m.to.as_ref() { Some(End::Column(c)) => self.which(m, c).map(|q| q.local), _ => None };
        let goes = m.events.iter().any(|e| matches!(e.role, EffectKind::Move | EffectKind::Copy)) || self.events.iter().any(|e| matches!(e.ev.fact, crate::facts::Fact::Move { .. } | crate::facts::Fact::Copy { .. }) && e.ev.place.as_ref().is_some_and(|q| q.local == p.local)
            && (e.row == row && !m.events.is_empty() || matches!(&e.ev.dest, Some(crate::facts::FactDest::Place(d)) if Some(d.local) == to)));
        let goes = goes || m.events.is_empty() && matches!(m.to.as_ref(), Some(End::Column(c)) if self.gets_one(m, c, row)) && self.events.iter().any(|e| matches!(e.ev.fact, crate::facts::Fact::Move { .. } | crate::facts::Fact::Copy { .. }) && e.ev.place.as_ref().is_some_and(|q| q.local == p.local));
        // (Into a value without a name: what surely is moved or copied out of it.)
        let goes = goes || matches!(m.to.as_ref(), Some(End::Column(c)) if c.label.starts_with("(temporary")) && self.events.iter().any(|e| matches!(e.ev.fact, crate::facts::Fact::Move { .. } | crate::facts::Fact::Copy { .. }) && e.ev.place.as_ref().is_some_and(|q| q.local == p.local));
        if to.is_some() && !goes && !from.label.starts_with("(temporary") { return None; }
        let (what, copies) = (self.in_words(p, self.told(from)), m.events.iter().any(|e| e.role == EffectKind::Copy));
        match m.to.as_ref()? {
            End::Column(c) => {
                let q = self.which(m, c)?;
                let to = self.in_words(q, self.told(c));
                // (`ref x` in a pattern.)
                if self.is_ref(q) && !self.is_ref(p) && !copies {
                    let l = self.loan_between(p.local, q.local)?;
                    let how = if l.kind == crate::facts::FactBorrowKind::Shared { How::Shared } else { How::Mutable };
                    return Some(Claim::BorrowMade { by: By::Holder(to), what, how, then: Then::Made });
                }
                // (Nothing arrives there on this row: the arrow gives a loan back.)
                let rows = m.rows?;
                let arrives = self.events.iter().any(|e| (rows.0.0..=rows.1.0).contains(&e.row) && matches!(e.ev.fact, Fact::Init { .. }) && e.ev.place.as_ref().is_some_and(|x| x.local == q.local))
                    // (A long `let` fills it where it ends.)
                    || self.let_ends(q.local).is_some_and(|r| (rows.0.0..=rows.1.0).contains(&r));
                if !arrives && self.is_var(self.told(c)) {
                    let how = if self.noun(p).as_deref() == Some("immutable reference") { How::Shared } else { How::Mutable };
                    return self.lent_to(q, how, rows.0.0).map(|how| Claim::BorrowEnds { why: None, how, of: vec![to], line: None });
                }
                // (The iterator of a `for` hands out one after the other.)
                if from.label.starts_with("(temporary") && self.noun(p).is_some_and(|n| n.contains("Iter") || n.starts_with("Range")) {
                    return Some(Claim::GetsNext { what: to, noun: self.noun(q) });
                }
                // (`let (a, b) = pair()`: only a part of it goes there.)
                let part = self.ty(p).zip(self.ty(q)).is_some_and(|(p, q)| self.tcx.erase_and_anonymize_regions(p) != self.tcx.erase_and_anonymize_regions(q));
                let what = if part && !what.starts_with("a part of") { Name::of(p, format!("a part of {what}")) } else { what };
                Some(Claim::Goes { what, to, copied: copies || self.is_copy(q) })
            }
            // (What a call gave goes on to the caller, or a part of it.)
            End::Caller => Some(if copies { Claim::CopiedToCaller { caller: self.caller(), what, into: false } } else { Claim::Moves { what, to: super::claim::To::Caller(self.caller()) } }),
            End::Function(f) => Some(if copies || self.is_copy(p) { Claim::CopiedTo { what, to: f.as_str().into(), into: true } } else { Claim::Moves { what, to: super::claim::To::Call(f.clone()) } }),
            _ => None,
        }
    }

    /// How the borrow of `p` that ends around this row was made.
    fn lent_to(&self, p: &PlaceId, otherwise: How, row: usize) -> Option<How> {
        let ends = |l: &LoanInfo| self.events.iter().any(|e| e.row == row && matches!(e.ev.fact, Fact::BorrowEnd { loan, .. } if loan == l.loan));
        let mut all = self.facts.loans.iter().filter(|l| l.lender_place.as_ref().is_some_and(|q| q.local == p.local));
        let mine = all.clone().find(|l| ends(l)).or_else(|| all.next());
        Some(mine.map_or(otherwise, |l| if l.kind == crate::facts::FactBorrowKind::Shared { How::Shared } else { How::Mutable }))
    }

    /// This variable gets its first value on this row.
    fn gets_one(&self, m: &Mark, c: &crate::facts::marks::Column, row: usize) -> bool {
        self.which(m, c).is_some_and(|p| self.let_ends(p.local) == Some(row) || self.events.iter().any(|e| e.row == row && matches!(e.ev.fact, crate::facts::Fact::Init { reassign: false, .. }) && e.ev.place.as_ref().is_some_and(|q| q.local == p.local)))
    }

    /// An arrow back to what was borrowed: why the borrow ends, if it ends on
    /// every way here.
    fn back_to_lender(&self, m: &Mark, row: usize) -> Option<super::claim::Sentence> {
        let lender = m.to.as_ref().and_then(End::column)?;
        let from = m.on.as_ref().and_then(End::column)?;
        // (Its end gets a value here: that is what it brings.)
        if m.events.is_empty() && self.gets_one(m, lender, row) { return None; }
        // (The variable it starts from had this very borrow.)
        let had = |e: &Event<'_>, l: &LoanInfo| from.label.starts_with('(') || from.places.iter().any(|p| e.ev.loan_holders.iter().any(|h| h.local == p.local) || self.keeper(l).is_some_and(|k| k.local == p.local) || l.direct_holders.iter().chain(&l.via_call).any(|h| h.local == p.local));
        if m.events.iter().any(|e| e.role == EffectKind::Borrow) { return None; }
        let loan = |e: &&Event<'_>| match e.ev.fact { Fact::BorrowEnd { loan, .. } => self.loan(loan), _ => None };
        let of_it = |l: &LoanInfo| l.lender_place.as_ref().is_some_and(|p| lender.places.iter().any(|q| q.local == p.local));
        let (e, l) = self.events.iter().filter(|e| e.row == row).find_map(|e| Some((e, loan(&e).filter(|l| of_it(l) && had(e, l))?)))?;
        // (On some ways only: on which.)
        let when = self.heading(&[e], row)?;
        Some(super::claim::Sentence { when: (!when.is_empty()).then_some(super::ways::Case(when)), claim: self.plain_end(e, l)? })
    }

    /// Where the result of a call goes.
    fn result(&self, m: &Mark) -> Option<Claim> {
        if m.kind != MarkKind::Arrow { return None; }
        if m.on == Some(End::Returned) {
            return Some(Claim::CallerGetsThis { caller: self.caller(), noun: self.noun(&PlaceId::local(RETURN_PLACE)).filter(|n| n != "value") });
        }
        let of = match m.on.as_ref()? {
            End::Function(f) => f.clone(),
            // (A closure in a variable, or a function given as a parameter.)
            End::Column(c) => {
                if !m.events.iter().any(|e| matches!(e.slot, crate::facts::effects::EffectSlot::Result)) { return None; }
                self.told(c).to_owned()
            }
            _ => return None,
        };
        Some(match m.to.as_ref()? {
            End::Caller => Claim::CallerGetsResult { caller: self.caller(), of },
            End::Column(c) if c.label.starts_with('(') => Claim::ResultIsTemporary { of },
            End::Column(c) => {
                let (p, row) = (self.which(m, c)?, m.rows?.0.0);
                // (`*self = …`: the reference stays, what it points to gets the value.)
                let inits: Vec<&Event<'_>> = self.events.iter().filter(|e| e.row == row && matches!(e.ev.fact, crate::facts::Fact::Init { .. }) && e.ev.place.as_ref().is_some_and(|q| p.contains(q))).collect();
                let behind = |q: &PlaceId| q.projection.get(p.projection.len()) == Some(&crate::facts::EndProjection::Deref);
                let what = match &inits[..] {
                    [e, ..] if self.is_ref(p) && inits.iter().all(|e| e.ev.place.as_ref().is_some_and(behind)) => self.named(e.ev.place.as_ref()?, e.ev.occurrence.at),
                    _ => self.column_as(p, self.told(c)),
                };
                Claim::GetsFromResult { what, of }
            }
            _ => return None,
        })
    }
}
