//! What is left: marks at which something happens that the other files have
//! no sentence for, told in the plainest one, and pieces of a line without a
//! point of their own, which say what the piece before or after them says.
use super::claim::{Claim, How, Limits, Sentence, Text};
use super::*;
use crate::facts::marks::{Mark, MarkKind, Shows};

/// Returns the marks whose text said something else than they show, and was
/// read anew: for the tests, since each is a mistake further up.
pub(super) fn tell(accounts: &BTreeMap<u32, Account<'_, '_>>, marks: &[Mark], texts: &mut [Text]) -> Vec<usize> {
    let mut repaired = vec![];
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
    // The piece is drawn in one state. A text that says another one was read at
    // the wrong point (behind the dot the piece ends at, or in another arm).
    for (n, (m, text)) in marks.iter().zip(&mut *texts).enumerate().filter(|(_, (m, _))| line(m)) {
        let (Some(a), Some(c), Some(state), Some((row, end))) = (m.body.and_then(|b| accounts.get(&b)), m.column(), m.state, m.rows) else { continue };
        if !text.is_empty() && contradicts(text, state.shows) { repaired.push(n); if std::env::var_os("RV3_ACCOUNT_WHO").is_some() { eprintln!("REPAIRED {} {row:?} {:?} {}", c.label, state.shows, super::claim::print(text)); } }
        if !text.is_empty() && !contradicts(text, state.shows) { continue; }
        let Some(p) = a.which(m, c) else { continue };
        let own = m.path.from.iter().chain(&m.path.on).chain(&m.path.to).filter_map(|cut| {
            let claims = a.state(Default::default(), p, a.told(c), row.0, Some(a.cut_point(cut.at)), end.0 + usize::from(end == row))?;
            Some(claims.into_iter().map(Sentence::from).collect::<Text>())
        }).find(|t| !t.is_empty() && says_state(t) && !contradicts(t, state.shows));
        if let Some(t) = own.or_else(|| Some(a.as_drawn(p, a.told(c), state.shows, &m.because)).filter(|t| !t.is_empty())) { *text = t; }
    }
    repaired
}

fn has(text: &Text, is: fn(&Claim) -> bool) -> bool { text.iter().any(|s| is(&s.claim)) }
fn lent(c: &Claim) -> bool { matches!(c, Claim::Borrowed { .. } | Claim::Restricted { .. }) }
fn no_use(c: &Claim) -> bool { matches!(c, Claim::Restricted { limits: Limits::NoUse, .. }) }
fn free(c: &Claim) -> bool { matches!(c, Claim::CanChange { .. } | Claim::NotMut { .. } | Claim::OnlyReads { .. }) }
/// (That it can't be used, without a borrow beside it.)
fn gone(text: &Text) -> bool { has(text, no_use) && !has(text, |c| matches!(c, Claim::Borrowed { .. })) || has(text, |c| matches!(c, Claim::Barred { .. } | Claim::NotInScope { .. } | Claim::MovedOut { whole: None, .. })) }
/// It speaks of the value, not of the path or of a temporary.
fn says_state(text: &Text) -> bool { gone(text) || has(text, |c| lent(c) || free(c) || matches!(c, Claim::Holds { .. } | Claim::IsReference { .. } | Claim::IsBorrowing { .. } | Claim::Is { .. } | Claim::MovedOut { .. })) }

/// The text says another state than the piece shows. (The same question as in
/// rustviz-lib/tests/pages.rs, which asks it of the finished page.)
fn contradicts(text: &Text, shows: Shows) -> bool {
    if !has(text, |c| lent(c) || free(c)) && !gone(text) { return false; }
    let is_free = has(text, free) && !has(text, lent);
    match shows {
        Shows::Lent => is_free,
        Shows::ReadOnly => is_free || has(text, no_use),
        Shows::All => gone(text) || has(text, no_use),
        Shows::NoValue | Shows::Refused | Shows::CountedGone => is_free && !gone(text),
        _ => false,
    }
}

impl Account<'_, '_> {

    /// What the piece itself shows.
    fn as_drawn(&self, p: &PlaceId, name: &str, shows: Shows, because: &[crate::facts::marks::Because]) -> Text {
        let what = self.column_as(p, name);
        // (That it is borrowed only by the loans the piece was drawn for.)
        let lent = |how| super::lent::Loans::only(how, self.lent_because(because, p, &what)).into_iter().flat_map(|l| l.all().to_vec()).map(|loan| Claim::Borrowed { loan, by: vec![] }).collect::<Vec<_>>();
        let claims = match shows {
            Shows::All => {
                let holds = Claim::Holds { what: what.clone(), owns: self.needs_drop(p), noun: self.noun(p).filter(|n| n != "value") };
                let behind = p.projection.contains(&crate::facts::EndProjection::Deref);
                let mutable = self.body.local_decls[p.local].mutability.is_mut();
                let can = if behind || !self.facts.bindings.locals.contains_key(&p.local) { None } else if mutable { Some(Claim::CanChange { through: None }) } else { self.not_mut(p) };
                std::iter::once(holds).chain(can).collect()
            }
            Shows::ReadOnly => lent(How::Shared).into_iter().chain((!self.is_copy(p)).then(|| Claim::Restricted { what: what.clone(), line: None, limits: Limits::Read })).collect(),
            Shows::Lent => lent(How::Mutable).into_iter().chain([Claim::cant_use(what.clone())]).collect(),
            Shows::NoValue | Shows::Refused | Shows::CountedGone => vec![Claim::cant_use(what)],
            _ => vec![],
        };
        claims.into_iter().map(Sentence::from).collect()
    }
}
