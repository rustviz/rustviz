//! What is left: marks at which something happens that the other files have
//! no sentence for, told in the plainest one, and pieces of a line without a
//! point of their own, which say what the piece before or after them says.
use super::claim::{By, Claim, Drops, How, Name, Next, Sentence, Text, Then};
use super::ways::Case;
use super::*;
use crate::facts::marks::{End, Mark, MarkKind};
use crate::facts::{Fact, FactBorrowKind};

pub(super) fn tell(accounts: &BTreeMap<u32, Account<'_, '_>>, marks: &[Mark], texts: &mut [Text]) {
    for (m, text) in marks.iter().zip(&mut *texts).filter(|(m, t)| t.is_empty() && !m.events.is_empty() && matches!(m.kind, MarkKind::Dot | MarkKind::Arrow | MarkKind::Call)) {
        let (Some(a), Some((row, _))) = (m.body.and_then(|b| accounts.get(&b)), m.rows) else { continue };
        *text = a.in_short(m, row.0);
    }
    let line = |m: &Mark| matches!(m.kind, MarkKind::Line { .. });
    // (A piece can take it from one that has just got it.)
    for _ in 0..4 {
        let mut found = vec![];
        for (n, m) in marks.iter().enumerate().filter(|(n, m)| line(m) && texts[*n].is_empty()) {
            let Some((top, end)) = m.rows else { continue };
            let mine = |o: &Mark| o.body == m.body && o.column() == m.column();
            // Nothing happens to the variable where the two pieces meet.
            let quiet = |row| !marks.iter().any(|o| o.kind == MarkKind::Dot && mine(o) && !o.events.is_empty() && o.rows.is_some_and(|r| r.0 == row));
            let beside = marks.iter().zip(&*texts).filter(|(o, t)| line(o) && !t.is_empty() && mine(o) && o.state == m.state)
                .find(|(o, _)| o.rows.is_some_and(|r| r.1 == top && quiet(top) || r.0 == end && quiet(end)));
            if let Some((_, t)) = beside { found.push((n, t.clone())); }
        }
        if found.is_empty() { break; }
        for (n, t) in found { texts[n] = t; }
    }
}

impl Account<'_, '_> {
    fn in_short(&self, m: &Mark, row: usize) -> Text {
        let mut out: Text = vec![];
        for e in self.events.iter().filter(|e| m.events.iter().any(|id| super::page::matches(e, id, false))) {
            let Some(claims) = self.one_event(m, e) else { continue };
            let when = Some(self.heading(&[e], row).unwrap_or_else(|| "On some of the paths here, ".into())).filter(|h| !h.is_empty()).map(Case);
            for claim in claims { let s = Sentence { when: when.clone(), claim }; if !out.contains(&s) { out.push(s); } }
        }
        out
    }

    fn one_event(&self, m: &Mark, e: &Event<'_>) -> Option<Vec<Claim>> {
        let name = |end: Option<&End>| { let c = end?.column()?; Some(self.column_as(c.places.first()?, self.told(c))) };
        let how = |loan: usize| if self.loan(loan).is_some_and(|l| l.kind != FactBorrowKind::Shared) { How::Mutable } else { How::Shared };
        if m.kind == MarkKind::Arrow {
            let (from, to): (Name, Name) = (name(m.on.as_ref())?, name(m.to.as_ref())?);
            return Some(vec![match &e.ev.fact {
                Fact::Move { .. } => Claim::Goes { what: from, to, copied: false },
                Fact::Copy { .. } => Claim::Goes { what: from, to, copied: true },
                Fact::Borrow { loan, .. } => Claim::BorrowMade { by: By::Holder(to), what: from, how: how(*loan), then: Then::Made },
                Fact::BorrowEnd { loan, .. } => Claim::BorrowEnds { why: None, how: how(*loan), of: vec![to] },
                _ => return None,
            }]);
        }
        let place = e.ev.place.as_ref()?;
        let what = self.named(place, e.ev.occurrence.at);
        if m.kind == MarkKind::Call {
            return match &e.ev.fact { Fact::Borrow { loan, .. } => Some(vec![Claim::BorrowMade { by: By::ThisCall, what, how: how(*loan), then: Then::Made }]), _ => None };
        }
        if matches!(e.ev.fact, Fact::Drop { .. }) && self.gone_before(e) { return Some(vec![Claim::OutOfScope { what, drops: Drops::Nothing }, Claim::NothingLeft]); }
        let own = m.column().and_then(|c| c.places.first());
        let does = self.next(e, own.filter(|p| p.contains(place) || place.contains(p)).unwrap_or(place))?;
        Some(vec![match does {
            Next::Borrowed { mutably } => Claim::BorrowMade { by: By::ThisLine, what, how: if mutably { How::Mutable } else { How::Shared }, then: Then::Made },
            Next::Read => Claim::Reads { what, only: false, also: false },
            Next::Gets => Claim::Changes { what, needs_mut: None },
            does => Claim::Next { what, does, line: None, sure: true },
        }])
    }
}
