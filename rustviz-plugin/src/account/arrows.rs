//! Arrows and call signs that name no event of their own, or one whose ways
//! have no short name: what a call returns, what goes to the caller, and what
//! the dot at one of their ends already says of the other.
use super::claim::{By, Claim, How, Name, Text, Then};
use super::*;
use crate::facts::marks::{End, Mark, MarkKind};
use crate::facts::effects::{EffectId, EffectKind};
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
        let to = ends[1].and_then(|c| Some(a.column_as(c.places.first()?, a.told(c)).text));
        let other = match (&m.to, &to) { (Some(End::Caller), _) => Other::Caller, (_, Some(to)) if ends[0].is_some() => Other::Column(to), _ => Other::Any };
        let at_an_end = |i: &usize| marks[*i].kind == MarkKind::Dot && marks[*i].rows.is_some_and(|r| r.0 == row || r.0 == last) && ends.iter().flatten().any(|e| marks[*i].column() == Some(e));
        let said = |other: &Other<'_>| (0..marks.len()).filter(at_an_end).map(|i| texts[i].iter().filter(|s| other.is_in(&s.claim)).cloned().collect::<Text>()).find(|t| !t.is_empty());
        let said = said(&other).or_else(|| Some(vec![a.back_to_lender(m, row.0)?.into()])).or_else(|| said(&Other::Any)).or_else(|| Some(vec![a.passes_on(m)?.into()])).unwrap_or_default();
        texts[n] = said;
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
        let p = from.places.first()?;
        if m.kind != MarkKind::Arrow || m.events.iter().any(|e| matches!(e.role, EffectKind::Borrow | EffectKind::BorrowEnd | EffectKind::HoldEnd)) { return None; }
        let (what, copies) = (self.in_words(p, self.told(from)), m.events.iter().any(|e| e.role == EffectKind::Copy));
        match m.to.as_ref()? {
            End::Column(c) => {
                let q = c.places.first()?;
                let to = self.in_words(q, self.told(c));
                // (`ref x` in a pattern.)
                if self.is_ref(q) && !self.is_ref(p) {
                    let how = if self.noun(q).as_deref() == Some("mutable reference") { How::Mutable } else { How::Shared };
                    return Some(Claim::BorrowMade { by: By::Holder(to), what, how, then: Then::Made });
                }
                // (Nothing arrives there on this row: the arrow gives a loan back.)
                let rows = m.rows?;
                let arrives = self.events.iter().any(|e| (rows.0.0..=rows.1.0).contains(&e.row) && matches!(e.ev.fact, Fact::Init { .. }) && e.ev.place.as_ref().is_some_and(|x| x.local == q.local));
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

    /// An arrow back to what was borrowed: why the borrow ends, if it ends on
    /// every way here.
    fn back_to_lender(&self, m: &Mark, row: usize) -> Option<Claim> {
        let lender = m.to.as_ref().and_then(End::column)?;
        m.on.as_ref().and_then(End::column)?;
        if m.events.iter().any(|e| e.role == EffectKind::Borrow) { return None; }
        let loan = |e: &&Event<'_>| match e.ev.fact { Fact::BorrowEnd { loan, .. } => self.loan(loan), _ => None };
        let of_it = |l: &LoanInfo| l.lender_place.as_ref().is_some_and(|p| lender.places.iter().any(|q| q.local == p.local));
        let (e, l) = self.events.iter().filter(|e| e.row == row).find_map(|e| Some((e, loan(&e).filter(|l| of_it(l))?)))?;
        self.plain_end(e, l)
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
            End::Column(c) => Claim::GetsFromResult { what: Name::of(c.places.first()?, self.told(c)), of },
            _ => return None,
        })
    }
}
