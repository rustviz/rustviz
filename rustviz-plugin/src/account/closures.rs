//! What a closure's body does to the variables it captured, told where the
//! closure is made and where it is called. A closure is a function of its
//! own and has its own account; what a call of it runs is in the callee's
//! type, and which variable a capture is, in the MIR that makes the closure.
use super::claim::{Claim, Name, Runs, Sentence, Text};
use super::paths::Step;
use super::ways::Case;
use super::*;
use crate::facts::marks::{Mark, MarkKind};
use crate::facts::call_relationships::CallKind;
use crate::facts::{EndProjection, Fact, FactBorrowKind, FactDest};
use rustc_hir::def_id::DefId;
use rustc_middle::mir::{Operand, Rvalue, StatementKind, TerminatorKind, START_BLOCK};
use rustc_middle::ty::{ClosureKind, TyKind};
use serde::Serialize;

/// What one run of the body does to a capture.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub(crate) enum Does {
    Changes,
    /// It has a mutable reference to it made, or calls something with one.
    CanChange,
    /// Immutably, but what is inside can change all the same (a `Cell`).
    Borrows,
    /// Nothing but this, on any way.
    OnlyReads,
    /// To whoever called it.
    Returns,
    Moves,
    Drops,
}

/// One of these, with the ways through the body it happens on.
struct Doing {
    /// The part of the captured place.
    part: Vec<EndProjection>,
    does: Does,
    when: Option<Case>,
    /// On every run, or on every one with `when`. Else: on some.
    sure: bool,
}

/// A variable (or a part of one) as a closure has it.
struct Captured { place: PlaceId, field: usize, by_ref: bool, at: Location, row: usize, holder: Option<PlaceId> }

/// Adds to the marks' texts what the closures around them do.
pub(super) fn tell(accounts: &BTreeMap<u32, Account<'_, '_>>, marks: &[Mark], texts: &mut [Text]) {
    for (body, a) in accounts {
        let on = |row: usize| marks.iter().enumerate().filter(move |(_, m)| m.kind == MarkKind::Dot && m.body == Some(*body) && m.rows.is_some_and(|r| r.0.0 == row));
        let mut add = |n: usize, claim: Claim| {
            let text = &mut texts[n];
            if text.is_empty() || text.iter().any(|s| s.claim == claim) { return; }
            // Behind what is said of the borrow, the move or the call itself.
            let call = matches!(claim, Claim::ClosureDoes { runs: Runs::ThisCall, .. });
            let about = |s: &Sentence| if call { matches!(s.claim, Claim::ClosureDoes { .. } | Claim::BorrowMade { .. } | Claim::Moves { .. } | Claim::CantUseAfter { .. }) } else { !matches!(s.claim, Claim::OutOfScope { .. }) };
            let at = text.iter().rposition(about).unwrap_or(0);
            let when = text[at].when.clone();
            text.insert(at + 1, Sentence { when, claim });
        };
        for closure in a.closures() {
            let Some(inner) = closure.is_local().then(|| accounts.get(&closure.index.as_u32())).flatten() else { continue };
            let captured = a.captured(closure);
            // Where it is made: on the variable it takes.
            for c in &captured {
                let columns: Vec<(usize, &PlaceId)> = on(c.row).flat_map(|(n, m)| m.column().into_iter().flat_map(move |k| k.places.iter().map(move |p| (n, p)))).filter(|(_, p)| p.contains(&c.place)).collect();
                let Some(nearest) = columns.iter().map(|(_, p)| p.projection.len()).max() else { continue };
                let runs = match &c.holder {
                    Some(h) if inner.called_once() => Runs::Once(a.named(h, c.at)),
                    Some(h) => Runs::Each(a.named(h, c.at)),
                    None => Runs::Closure,
                };
                for d in inner.does(c).into_iter().filter(|d| d.does != Does::OnlyReads || !c.by_ref) {
                    for (n, _) in columns.iter().filter(|(_, p)| p.projection.len() == nearest) { add(*n, a.doing(runs.clone(), c, &d)); }
                }
            }
            // Where it is called: on the closure.
            for call in a.facts.call_relationships.calls.iter().filter(|k| matches!(k.kind, CallKind::Fn | CallKind::FnMut | CallKind::FnOnce) && a.calls(k.location) == Some(closure)) {
                for (n, _) in on(call.row).filter(|(_, m)| m.column().is_some_and(|k| k.places.iter().any(|p| a.closure_in(p) == Some(closure)))) {
                    for c in &captured { for d in inner.does(c).into_iter().filter(|d| !matches!(d.does, Does::OnlyReads | Does::Borrows)) { add(n, a.doing(Runs::ThisCall, c, &d)); } }
                }
            }
        }
    }
}

impl<'tcx> Account<'_, 'tcx> {
    pub(super) fn named(&self, p: &PlaceId, at: Location) -> Name { Name::of(p, super::place::name(&self.exact_place(p, at))) }

    /// The closures this function makes, in the order of the source.
    fn closures(&self) -> Vec<DefId> {
        let mut out = vec![];
        for c in &self.facts.call_relationships.captures { if !out.contains(&c.closure) { out.push(c.closure); } }
        out
    }

    fn captured(&self, closure: DefId) -> Vec<Captured> {
        self.facts.call_relationships.captures.iter().filter(|c| c.closure == closure && !self.facts.dead_blocks.contains(&c.aggregate.block)).filter_map(|c| {
            let at = c.issue.unwrap_or(c.aggregate);
            let StatementKind::Assign(a) = &self.body[at.block].statements.get(at.statement_index)?.kind else { return None };
            let (place, by_ref) = match &a.1 {
                Rvalue::Ref(_, _, p) => (*p, true),
                Rvalue::Aggregate(_, parts) => match parts.iter().nth(c.field)? { Operand::Move(p) | Operand::Copy(p) => (*p, false), _ => return None },
                _ => return None,
            };
            let e = self.events_at(at).next()?;
            let holder = match &e.ev.dest { Some(FactDest::ClosurePlace(p)) if self.facts.bindings.locals.contains_key(&p.local) => Some(p.clone()), _ => None };
            Some(Captured { place: PlaceId::new(self.tcx, place), field: c.field, by_ref, at, row: e.row, holder })
        }).collect()
    }

    fn closure_in(&self, p: &PlaceId) -> Option<DefId> { match self.ty(p)?.peel_refs().kind() { TyKind::Closure(d, _) => Some(*d), _ => None } }

    /// The closure a call runs, by the type of what is called.
    fn calls(&self, at: Location) -> Option<DefId> {
        let TerminatorKind::Call { args, .. } = &self.body[at.block].terminator().kind else { return None };
        match args.first()?.node.ty(&self.body.local_decls, self.tcx).peel_refs().kind() { TyKind::Closure(d, _) => Some(*d), _ => None }
    }

    /// Its body takes what it captured: it can be called only once.
    fn called_once(&self) -> bool {
        matches!(self.tcx.type_of(self.facts.def_id).instantiate_identity().skip_norm_wip().kind(), TyKind::Closure(_, args) if args.as_closure().kind_ty().to_opt_closure_kind() == Some(ClosureKind::FnOnce))
    }

    /// What this body does to one capture.
    fn does(&self, c: &Captured) -> Vec<Doing> {
        let mut found: Vec<(Vec<EndProjection>, Does, Vec<&Event<'_>>)> = vec![];
        for e in self.events_of(rustc_middle::mir::Local::from_usize(1)) {
            let Some(p) = e.ev.place.as_ref().filter(|p| p.local.as_usize() == 1) else { continue };
            // (Through a reference to the closure itself: `(*_1).0`.)
            let steps = p.projection.strip_prefix(&[EndProjection::Deref]).unwrap_or(&p.projection);
            let part = match steps.split_first() {
                Some((EndProjection::Field(f), rest)) if *f == c.field => if c.by_ref { rest.strip_prefix(&[EndProjection::Deref]) } else { Some(rest) },
                _ => None,
            };
            let Some(part) = part else { continue };
            let does = match &e.ev.fact {
                Fact::Init { .. } => Does::Changes,
                Fact::Move { .. } if matches!(e.ev.dest, Some(FactDest::Return)) => Does::Returns,
                Fact::Move { .. } => Does::Moves,
                Fact::Borrow { loan, .. } => match self.loan(*loan).map(|l| l.kind) { Some(FactBorrowKind::Shared) | None if e.ev.place.as_ref().is_some_and(|p| self.cell(p)) => Does::Borrows, Some(FactBorrowKind::Shared) | None => Does::OnlyReads, Some(_) => Does::CanChange },
                Fact::Copy { .. } => Does::OnlyReads,
                Fact::Drop { at_reassign: false, .. } => Does::Drops,
                _ => continue,
            };
            match found.iter_mut().find(|f| f.0 == part && f.1 == does) { Some(f) => f.2.push(e), None => found.push((part.to_vec(), does, vec![e])) }
        }
        // (To read it as well is nothing to tell.)
        if found.iter().any(|f| f.1 != Does::OnlyReads) { found.retain(|f| f.1 != Does::OnlyReads); }
        found.into_iter().map(|(part, does, events)| {
            let (when, sure) = self.on_which_runs(&events);
            Doing { part, does, when, sure }
        }).collect()
    }

    /// The condition these events have for the whole body.
    fn on_which_runs(&self, events: &[&Event<'_>]) -> (Option<Case>, bool) {
        // (Told on another row: with its line.)
        self.on_which_ways(&[START_BLOCK.start_location()], &[], events, 0)
    }

    /// On which of the ways from here these events happen, and whether they
    /// do on every one of them. All these ways have passed `given`.
    pub(super) fn on_which_ways(&self, from: &[Location], given: &[Step], events: &[&Event<'_>], row: usize) -> (Option<Case>, bool) {
        let points: Vec<_> = events.iter().map(|e| self.point(e.ev)).collect();
        if from.iter().all(|f| self.reaches_always(*f, &points)) { return (None, true); }
        // The first test that all of them have passed.
        let mut first = events.iter().map(|e| self.steps(Self::site(e.ev), None).into_iter().find(|s| !given.contains(s)));
        let Some(Some(one)) = first.next().filter(|o| first.all(|s| s == *o)) else { return (None, false) };
        // All that it leads to has the event, or has had it.
        let all = self.points.values().flatten().filter(|q| self.steps(**q, None).contains(&one)).all(|q| self.reaches_always(*q, &points) || self.passed(*q, &points));
        match self.name(one, row, points[0].0) { Some(n) => (Some(Case(n)), all), None => (None, false) }
    }

    fn doing(&self, runs: Runs, c: &Captured, d: &Doing) -> Claim {
        let mut place = c.place.clone();
        place.projection.extend(d.part.iter().cloned());
        Claim::ClosureDoes { runs, does: d.does.clone(), what: self.named(&place, c.at), when: d.when.clone(), sure: d.sure }
    }
}
