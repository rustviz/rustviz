//! Arrows and call signs that name no event of their own, or one whose ways
//! have no short name: what a call returns, what goes to the caller, and what
//! the dot at one of their ends already says of the other.
use super::claim::{Claim, Name, Text};
use super::*;
use crate::facts::marks::{End, Mark, MarkKind};
use rustc_middle::mir::RETURN_PLACE;

pub(super) fn tell(accounts: &BTreeMap<u32, Account<'_, '_>>, marks: &[Mark], texts: &mut [Text]) {
    for n in 0..marks.len() {
        let m = &marks[n];
        if !matches!(m.kind, MarkKind::Arrow | MarkKind::Call) || !texts[n].is_empty() { continue; }
        let Some((row, last)) = m.rows else { continue };
        let owner = m.body.and_then(|b| accounts.get(&b)).or_else(|| accounts.values().filter(|a| (a.facts.first_line..=a.facts.last_line).contains(&row.0)).min_by_key(|a| a.facts.last_line - a.facts.first_line));
        let Some(a) = owner else { continue };
        if let Some(claim) = a.result(m) { texts[n] = vec![claim.into()]; continue; }
        // The dot at one end speaks of the other end.
        let ends = [m.on.as_ref(), m.to.as_ref()].map(|e| e.and_then(End::column));
        let to = ends[1].and_then(|c| Some(a.column_as(c.places.first()?, a.told(c)).text));
        let other = match (&m.to, &to) { (Some(End::Caller), _) => Other::Caller, (_, Some(to)) if ends[0].is_some() => Other::Column(to), _ => Other::Any };
        let at_an_end = |i: &usize| marks[*i].kind == MarkKind::Dot && marks[*i].rows.is_some_and(|r| r.0 == row || r.0 == last) && ends.iter().flatten().any(|e| marks[*i].column() == Some(e));
        let said = |other: &Other<'_>| (0..marks.len()).filter(at_an_end).map(|i| texts[i].iter().filter(|s| other.is_in(&s.claim)).cloned().collect::<Text>()).find(|t| !t.is_empty());
        let said = said(&other).or_else(|| said(&Other::Any)).unwrap_or_default();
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
        serde_json::Value::Object(o) => o.get("text").is_some_and(|t| t == name) || o.values().any(|v| names(v, name)),
        serde_json::Value::Array(a) => a.iter().any(|v| names(v, name)),
        _ => false,
    }
}

impl Account<'_, '_> {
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
