//! What is left: marks at which something happens that the other files have
//! no sentence for, told in the plainest one, and pieces of a line without a
//! point of their own, which say what the piece before or after them says.
use super::claim::{By, Claim, Drops, How, Limits, Name, Names, Next, Sentence, Sure, Text, Then, While};
use super::ways::Case;
use super::*;
use crate::facts::effects::{EffectId, EffectKind, EffectSlot};
use crate::facts::marks::{End, Mark, MarkKind, Shows, Without};
use crate::facts::{Fact, FactBorrowKind};

/// Returns the marks whose text said something else than they show, and was
/// read anew: for the tests, since each is a mistake further up.
pub(super) fn tell(accounts: &BTreeMap<u32, Account<'_, '_>>, marks: &[Mark], texts: &mut [Text]) -> Vec<usize> {
    let mut repaired = vec![];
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
    // The piece is drawn in one state. A text that says another one was read at
    // the wrong point (behind the dot the piece ends at, or in another arm).
    for (n, (m, text)) in marks.iter().zip(&mut *texts).enumerate().filter(|(_, (m, _))| line(m)) {
        let (Some(a), Some(c), Some(state), Some((row, end))) = (m.body.and_then(|b| accounts.get(&b)), m.column(), m.state, m.rows) else { continue };
        if !text.is_empty() && contradicts(text, state.shows) { repaired.push(n); if std::env::var_os("RV3_ACCOUNT_WHO").is_some() { eprintln!("REPAIRED {} {row:?} {:?} {}", c.label, state.shows, super::claim::print(text)); } }
        if !state.runs && !text.is_empty() && contradicts(text, state.shows) { *text = vec![Claim::WayNeverRuns.into()]; continue; }
        if !text.is_empty() && !contradicts(text, state.shows) { continue; }
        let Some(p) = a.which(m, c) else { continue };
        let own = m.path.from.iter().chain(&m.path.on).chain(&m.path.to).filter_map(|cut| {
            let claims = a.state(Default::default(), p, a.told(c), row.0, Some(a.cut_point(cut.at)), end.0 + usize::from(end == row))?;
            Some(claims.into_iter().map(Sentence::from).collect::<Text>())
        }).find(|t| !t.is_empty() && says_state(t) && !contradicts(t, state.shows));
        if let Some(t) = own.or_else(|| Some(a.as_drawn(p, a.told(c), state.shows)).filter(|t| !t.is_empty())) { *text = t; }
    }
    for n in (0..marks.len()).filter(|&n| marks[n].kind == MarkKind::Dot && texts[n].is_empty()).collect::<Vec<_>>() {
        let m = &marks[n];
        let (Some(a), Some((row, _)), Some(c)) = (m.body.and_then(|b| accounts.get(&b)), m.rows, m.column()) else { continue };
        let mine = |o: &Mark| o.body == m.body && o.column() == m.column();
        // An arrow that starts or ends here speaks of it.
        let arrow = marks.iter().zip(&*texts).find(|(o, t)| o.kind == MarkKind::Arrow && !t.is_empty() && o.body.is_none_or(|b| Some(b) == m.body) && o.rows.is_some_and(|r| r.0 == row || r.1 == row)
            && [o.column(), o.to.as_ref().and_then(End::column)].into_iter().flatten().any(|e| e.hash == c.hash));
        let lines = |here: &dyn Fn(&Mark) -> bool| marks.iter().filter(|o| line(o) && mine(o) && here(o)).filter_map(|o| Some(o.state?.shows)).collect::<Vec<_>>();
        let above = lines(&|o| o.rows.is_some_and(|r| r.1 == row));
        let below = lines(&|o| o.rows.is_some_and(|r| r.0 == row));
        texts[n] = arrow.map(|(_, t)| t.clone()).unwrap_or_else(|| a.of_a_silent_dot(m, &above, &below).into_iter().map(Sentence::from).collect());
    }
    repaired
}

fn has(text: &Text, is: fn(&Claim) -> bool) -> bool { text.iter().any(|s| is(&s.claim)) }
fn lent(c: &Claim) -> bool { matches!(c, Claim::Borrowed { .. } | Claim::Restricted { .. }) }
fn no_use(c: &Claim) -> bool { matches!(c, Claim::Restricted { limits: Limits::NoUse { .. }, .. }) }
fn free(c: &Claim) -> bool { matches!(c, Claim::CanChange { .. } | Claim::NotMut { .. } | Claim::OnlyReads { .. }) }
fn gone(c: &Claim) -> bool {
    matches!(c, Claim::MovedOut { .. } | Claim::CantUse { .. } | Claim::MayLack { .. } | Claim::NoValue { .. } | Claim::DeadCodeCounts { .. } | Claim::Barred { .. } | Claim::NotInScope { .. })
}
/// It speaks of the value, not of the path or of a temporary.
fn says_state(text: &Text) -> bool { has(text, |c| lent(c) || free(c) || gone(c) || matches!(c, Claim::Holds { .. } | Claim::HoldsBorrowing { .. } | Claim::IsReference { .. } | Claim::IsBorrowing { .. } | Claim::Is { .. } | Claim::PartsMovedOut { .. } | Claim::NotUsedAnyMore { .. })) }

/// The text says another state than the piece shows. (The same question as in
/// rustviz-lib/tests/pages.rs, which asks it of the finished page.)
fn contradicts(text: &Text, shows: Shows) -> bool {
    if !has(text, |c| lent(c) || free(c) || gone(c)) { return false; }
    let is_free = has(text, free) && !has(text, lent);
    match shows {
        Shows::Lent => is_free,
        Shows::ReadOnly => is_free || has(text, no_use),
        Shows::All => has(text, gone) || has(text, no_use),
        Shows::NoValue | Shows::Refused | Shows::CountedGone => is_free && !has(text, gone),
        _ => false,
    }
}

impl Account<'_, '_> {
    /// A column's name in a sentence: one without a variable by its type.
    pub(super) fn in_words(&self, p: &PlaceId, label: &str) -> Name {
        if !label.starts_with("(temporary") { return self.column_as(p, label); }
        let whole = PlaceId::local(p.local);
        let noun = self.noun(&whole).unwrap_or_else(|| "value".into());
        Name::of(p, if p.projection.is_empty() { format!("the temporary {noun}") } else { format!("a part of the temporary {noun}") })
    }

    /// A dot nothing else explains: by why it is drawn, else by how the line
    /// above it and the one below it differ. (If they don't, it stays silent.)
    fn of_a_silent_dot(&self, m: &Mark, above: &[Shows], below: &[Shows]) -> Vec<Claim> {
        let Some(c) = m.column() else { return vec![] };
        let part_of = |label: &str| label.rsplit_once('.').map(|(whole, _)| Name::from(whole));
        let Some(p) = self.which(m, c) else {
            // (A private field: no place of this function is about it alone.)
            let came = part_of(&c.label).filter(|_| m.without.contains(&Without::ParameterArrives));
            return came.map(|whole| Claim::CameWith { caller: self.caller(), what: c.label.as_str().into(), whole }).into_iter().collect();
        };
        let what = self.in_words(p, self.told(c));
        let has = |roles: &[EffectKind]| m.events.iter().any(|e| roles.contains(&e.role));
        if m.without.contains(&Without::NeverReturns) { return vec![Claim::PathEnds]; }
        if m.without.contains(&Without::ParameterArrives) && !p.projection.is_empty() {
            return vec![Claim::CameWith { caller: self.caller(), what, whole: self.column_as(&PlaceId::local(p.local), self.told(c).split('.').next().unwrap_or("")) }];
        }
        if has(&[EffectKind::TempDrop, EffectKind::Drop]) && c.label.starts_with("(temporary") {
            return vec![Claim::TemporaryDropped { noun: self.noun(p).unwrap_or_else(|| "value".into()), rest: false, when: None }];
        }
        if m.without.contains(&Without::PathEnds) || below.is_empty() && m.without.contains(&Without::ScopeEnds) {
            let whole = self.column_as(&PlaceId::local(p.local), self.told(c).split('.').next().unwrap_or(""));
            return if p.projection.is_empty() { vec![Claim::OutOfScope { what, drops: Drops::Nothing }] }
                else if p.projection.contains(&crate::facts::EndProjection::Deref) { vec![Claim::OnlyThisEnds { what: whole }, Claim::BelongsTo { what, whole: None }] }
                else { vec![Claim::PartOutOfScope { what, whole }] };
        }
        let Some(now) = below.first().filter(|b| below.iter().all(|o| o == *b)) else { return vec![] };
        if above.iter().all(|a| a == now) { return vec![]; }
        let lent = |s: &Shows| matches!(s, Shows::Lent | Shows::ReadOnly);
        match now {
            Shows::All if above.iter().any(lent) => vec![Claim::NotBorrowedAfter { of: vec![what] }],
            Shows::NoValue | Shows::Refused => vec![Claim::CantUseAfter { what, whole: false, until_new: false }],
            now => self.as_drawn(p, self.told(c), *now).into_iter().map(|s| s.claim).collect(),
        }
    }

    /// What the piece itself shows.
    fn as_drawn(&self, p: &PlaceId, name: &str, shows: Shows) -> Text {
        let what = self.column_as(p, name);
        let lent = |how| Claim::Borrowed { what: vec![what.clone()], how, sure: Sure::Is, by: Names::All(vec![]), more: vec![], reads: false };
        let claims = match shows {
            Shows::All => {
                let holds = Claim::Holds { what: what.clone(), owns: self.needs_drop(p), noun: self.noun(p).filter(|n| n != "value") };
                let behind = p.projection.contains(&crate::facts::EndProjection::Deref);
                let mutable = self.body.local_decls[p.local].mutability.is_mut();
                let can = (!behind && self.facts.bindings.locals.contains_key(&p.local)).then(|| if mutable { Claim::CanChange { through: None } } else { Claim::NotMut { what: self.column_as(&PlaceId::local(p.local), name.split('.').next().unwrap_or(name)), cell: self.cell(p) } });
                std::iter::once(holds).chain(can).collect()
            }
            Shows::ReadOnly => vec![lent(How::Shared), Claim::Restricted { what: what.clone(), during: While::Open, limits: Limits::Read { what: None, copy: self.is_copy(p) } }],
            Shows::Lent => vec![lent(How::Mutable), Claim::Restricted { what: what.clone(), during: While::Open, limits: Limits::NoUse { what: None } }],
            Shows::NoValue => vec![Claim::NoValue { what, yet: false }],
            Shows::Refused => vec![Claim::CantUse { what, until_new: false }],
            Shows::CountedGone => vec![Claim::DeadCodeCounts { what }],
            _ => vec![],
        };
        claims.into_iter().map(Sentence::from).collect()
    }

    fn in_short(&self, m: &Mark, row: usize) -> Text {
        let mut out: Text = vec![];
        // (The drawing can call it by another name: a write that points a
        // reference elsewhere is a first value to the account.)
        let same = |e: &Event<'_>, id: &EffectId| super::page::matches(e, id, false) || e.ev.occurrence.at == id.occurrence.at && match &id.slot { EffectSlot::Place(p) => e.ev.place.as_ref() == Some(p), EffectSlot::Operand(_) => EffectKind::of(&e.ev.fact) == id.role, _ => false };
        // (An arrow for a value that goes over tells no borrow's end.)
        let ends = m.events.iter().any(|id| matches!(id.role, EffectKind::BorrowEnd | EffectKind::HoldEnd));
        for e in self.events.iter().filter(|e| m.events.iter().any(|id| same(e, id)) && (ends || m.kind != MarkKind::Arrow || !matches!(e.ev.fact, Fact::BorrowEnd { .. }))) {
            let Some(claims) = self.one_event(m, e) else { continue };
            let when = self.heading(&[e], row).filter(|h| !super::meets::past(h)).or_else(|| self.whoever_comes(row, &[(e.ev.occurrence.at, None)]).then(String::new));
            for claim in claims {
                // (On ways without a name: it may happen here.)
                let claim = match (&when, claim) {
                    (Some(_), c) => c,
                    (None, Claim::BorrowEnds { how, of, .. }) => Claim::MayEnd { how, of },
                    (None, c @ (Claim::WaitsForLet { .. } | Claim::Reads { .. } | Claim::Indexes { .. } | Claim::Tested { .. })) => c,
                    (None, c) if super::page::can_be(&c) => Claim::May(Box::new(c)),
                    _ => continue,
                };
                let s = Sentence { when: when.clone().filter(|h| !h.is_empty()).map(Case), claim };
                if !out.contains(&s) { out.push(s); }
            }
        }
        if out.is_empty() { out = self.with_its_whole(m).map(Sentence::from).into_iter().collect(); }
        out
    }

    /// A part of a value (often of a temporary) that comes and goes with it.
    fn with_its_whole(&self, m: &Mark) -> Option<Claim> {
        let c = m.column().filter(|_| m.kind == MarkKind::Dot)?;
        let p = self.which(m, c).filter(|p| !p.projection.is_empty())?;
        let has = |roles: &[EffectKind]| m.events.iter().any(|e| roles.contains(&e.role));
        let (what, whole) = (self.column_as(p, self.told(c)), self.column_as(&PlaceId::local(p.local), self.told(c).split('.').next()?));
        if has(&[EffectKind::Init]) { return Some(Claim::GetsAsPart { what, new: false, whole }); }
        if !has(&[EffectKind::Drop, EffectKind::ScopeEnd, EffectKind::StorageDead, EffectKind::TempDrop]) { return None; }
        Some(if self.needs_drop(p) { Claim::OutOfScope { what: whole, drops: Drops::With(what) } } else { Claim::PartOutOfScope { what, whole } })
    }

    fn one_event(&self, m: &Mark, e: &Event<'_>) -> Option<Vec<Claim>> {
        // (On the mark's own row: an arm further down gets what the first line borrowed.)
        let row = m.rows.map_or(e.row, |r| r.0.0).max(e.row);
        let to = m.to.as_ref().and_then(End::column).or(m.column()).and_then(|c| self.which(m, c)).map(|p| p.local);
        let borrow = |loan: usize| self.borrow_for(e, loan, row, to.filter(|_| row > e.row));
        let name = |end: Option<&End>| { let c = end?.column()?; Some(self.column_as(self.which(m, c)?, self.told(c))) };
        let how = |loan: usize| if self.loan(loan).is_some_and(|l| l.kind != FactBorrowKind::Shared) { How::Mutable } else { How::Shared };
        if m.kind == MarkKind::Arrow {
            let (from, to): (Name, Name) = (name(m.on.as_ref())?, name(m.to.as_ref())?);
            return Some(vec![match &e.ev.fact {
                Fact::Move { .. } => Claim::Goes { what: from, to, copied: false },
                Fact::Copy { .. } => Claim::Goes { what: from, to, copied: true },
                Fact::Borrow { loan, .. } => return borrow(*loan),
                Fact::BorrowEnd { loan, .. } if self.loan(*loan).and_then(|l| l.lender_place.as_ref()).zip(to.place.as_ref()).is_some_and(|(l, t)| l.local == t.local) => Claim::BorrowEnds { why: None, how: how(*loan), of: vec![to], line: None },
                _ => return None,
            }]);
        }
        let place = e.ev.place.as_ref()?;
        let what = self.named(place, e.ev.occurrence.at);
        if m.kind == MarkKind::Call {
return match &e.ev.fact { Fact::Borrow { loan, .. } => borrow(*loan), _ => None };
        }
        if matches!(e.ev.fact, Fact::Drop { .. }) && self.gone_before(e) { return Some(vec![Claim::OutOfScope { what, drops: Drops::Nothing }, Claim::NothingLeft]); }
        if let Fact::Borrow { loan, .. } = &e.ev.fact { return borrow(*loan); }
        // (Its value comes only where a long `let` ends.)
        if let (Fact::Init { .. }, Some((arm, line))) = (&e.ev.fact, self.waits(e, place.local)) { return Some(vec![Claim::WaitsForLet { arm, to: self.named(&PlaceId::local(place.local), e.ev.occurrence.at), line }]); }
        let own = m.column().and_then(|c| self.which(m, c));
        let does = self.next(e, own.filter(|p| p.contains(place) || place.contains(p)).unwrap_or(place))?;
        Some(vec![match does {
            Next::Borrowed { mutably } => Claim::BorrowMade { by: By::ThisLine, what, how: if mutably { How::Mutable } else { How::Shared }, then: Then::Made },
            Next::Read => Claim::Reads { what, only: false, also: false },
            Next::Gets if matches!(e.ev.fact, Fact::Init { reassign: false, .. }) => Claim::HoldsNow { what, owns: self.needs_drop(place), noun: self.noun(place).filter(|n| n != "value") },
            Next::Gets => Claim::Changes { what, needs_mut: None },
            does => Claim::Next { what, does, line: None, sure: true },
        }])
    }
}
