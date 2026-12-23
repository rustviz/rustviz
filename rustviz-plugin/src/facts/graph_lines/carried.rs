//! Into which places a loan goes, by following the reference itself: from
//! place to place, into a part of a new value, into a call and out of it, or
//! into what a call has by `&mut` (`list.push(&x)`). Types only limit it: two
//! fields of one lifetime can each hold the loan, but only one got it.
use crate::facts::graph::View;
use crate::facts::left::{is_part, type_of};
use crate::facts::schema::{EndProjection, PlaceId};
use super::barred::{flows, reached};
use super::ends::Held;
use rustc_borrowck::consumers::{BodyWithBorrowckFacts, BorrowData};
use rustc_middle::mir::visit::Visitor;
use rustc_index::IndexVec;
use rustc_middle::mir::{AggregateKind, BasicBlock, Body, BorrowKind, Local, Location, Operand, Place, Rvalue, StatementKind, TerminatorKind};
use rustc_middle::ty::{Ty, TyCtxt, TyKind};
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

/// One way a value goes. (`whole`: what arrives is made of what left, not the
/// same value: a call's result, a reference. `at`: the instruction; none for
/// two names of one place, where it is there as soon as it is in the other.)
struct Step { from: PlaceId, to: PlaceId, whole: bool, at: Option<Location> }

/// The places a loan's reference goes into, each with the instructions that
/// put it there.
type Places = BTreeMap<PlaceId, BTreeSet<Location>>;

/// Where a body's values go, whatever the path.
/// (`gone`: what each instruction writes anew or moves away, as a whole.)
struct Carried<'a, 'tcx> { tcx: TyCtxt<'tcx>, body: &'a Body<'tcx>, steps: Vec<Step>, gone: BTreeMap<Location, Vec<PlaceId>>,
    /// The number of each block's first point, that of all points, and the blocks after each.
    starts: IndexVec<BasicBlock, usize>, points: usize, next: IndexVec<BasicBlock, Vec<BasicBlock>>, origins: RefCell<BTreeMap<PlaceId, BTreeSet<usize>>> }

/// (An element of a list is the list.)
fn cut(mut p: PlaceId) -> PlaceId {
    let element = |e: &EndProjection| matches!(e, EndProjection::Index(_) | EndProjection::ConstantIndex { .. } | EndProjection::Subslice { .. });
    if let Some(i) = p.projection.iter().position(element) { p.projection.truncate(i); }
    p
}

fn below(p: &PlaceId, more: &[EndProjection]) -> PlaceId { let mut p = p.clone(); p.projection.extend_from_slice(more); p }

/// What a call can change through an argument: what a `&mut` is to, also one a
/// closure has.
fn reaches<'tcx>(tcx: TyCtxt<'tcx>, body: &Body<'tcx>, by: &PlaceId) -> Vec<PlaceId> {
    let Some(ty): Option<Ty<'tcx>> = type_of(tcx, body, by) else { return Vec::new() };
    if ty.is_mutable_ptr() { return vec![below(by, &[EndProjection::Deref])]; }
    let TyKind::Closure(_, args) = ty.kind() else { return Vec::new() };
    args.as_closure().upvar_tys().iter().enumerate().filter(|(_, t)| t.is_mutable_ptr()).map(|(i, _)| below(by, &[EndProjection::Field(i), EndProjection::Deref])).collect()
}

impl<'a, 'tcx> Carried<'a, 'tcx> {
    fn new(tcx: TyCtxt<'tcx>, body: &'a Body<'tcx>) -> Self {
        let id = |p: Place<'tcx>| cut(PlaceId::new(tcx, p));
        let of = |o: &Operand<'tcx>| o.place().map(id);
        let mut steps = Vec::new();
        let mut gone: BTreeMap<Location, Vec<PlaceId>> = BTreeMap::new();
        for (block, data) in body.basic_blocks.iter_enumerated() {
            for (statement_index, s) in data.statements.iter().enumerate() {
                let l = Location { block, statement_index };
                if let StatementKind::StorageDead(local) = s.kind { gone.entry(l).or_default().push(PlaceId { local, projection: Vec::new() }); }
                let StatementKind::Assign(a) = &s.kind else { continue };
                let at = Some(l);
                let to = id(a.0);
                gone.entry(l).or_default().push(PlaceId::new(tcx, a.0));
                match &a.1 {
                    Rvalue::Ref(_, _, p) | Rvalue::RawPtr(_, p) => {
                        let what = id(*p);
                        // (What is put in through the reference is in there.)
                        steps.push(Step { from: below(&to, &[EndProjection::Deref]), to: what.clone(), whole: false, at: None });
                        steps.push(Step { from: what, to, whole: true, at });
                    }
                    Rvalue::Aggregate(kind, parts) => for (i, from) in parts.iter().enumerate().filter_map(|(i, o)| Some((i, of(o)?))) {
                        let (to, whole) = match &**kind {
                            AggregateKind::Adt(def, v, ..) if tcx.adt_def(*def).is_enum() => (below(&to, &[EndProjection::Downcast(v.index()), EndProjection::Field(i)]), false),
                            AggregateKind::Adt(..) | AggregateKind::Tuple | AggregateKind::Closure(..) => (below(&to, &[EndProjection::Field(i)]), false),
                            _ => (to.clone(), true),
                        };
                        steps.push(Step { from, to, whole, at });
                    },
                    Rvalue::Use(o, ..) | Rvalue::Cast(_, o, _) | Rvalue::Repeat(o, _) => if let Some(from) = of(o) { steps.push(Step { from, to, whole: false, at }); },
                    Rvalue::CopyForDeref(p) => steps.push(Step { from: id(*p), to, whole: false, at }),
                    _ => {}
                }
            }
            let TerminatorKind::Call { args, destination, .. } = &data.terminator().kind else { continue };
            let at = Some(body.terminator_loc(block));
            gone.entry(body.terminator_loc(block)).or_default().push(PlaceId::new(tcx, *destination));
            let args: Vec<PlaceId> = args.iter().filter_map(|a| of(&a.node)).collect();
            for (i, from) in args.iter().enumerate() {
                steps.push(Step { from: from.clone(), to: id(*destination), whole: true, at });
                for (_, by) in args.iter().enumerate().filter(|(j, _)| *j != i) {
                    for to in reaches(tcx, body, by) { steps.push(Step { from: from.clone(), to, whole: true, at }); }
                }
            }
        }
        // (Two `&mut` one of which came from the other are to one place.)
        let same: Vec<Step> = steps.iter().filter(|s| !s.whole && type_of(tcx, body, &s.from).is_some_and(|t| t.is_mutable_ptr()))
            .map(|s| Step { from: below(&s.to, &[EndProjection::Deref]), to: below(&s.from, &[EndProjection::Deref]), whole: false, at: None }).collect();
        steps.extend(same);
        struct Moves<'a, 'tcx> { tcx: TyCtxt<'tcx>, gone: &'a mut BTreeMap<Location, Vec<PlaceId>> }
        impl<'tcx> Visitor<'tcx> for Moves<'_, 'tcx> {
            fn visit_operand(&mut self, o: &Operand<'tcx>, at: Location) { if let Operand::Move(p) = o { self.gone.entry(at).or_default().push(PlaceId::new(self.tcx, *p)); } }
        }
        Moves { tcx, gone: &mut gone }.visit_body(body);
        let mut points = 0;
        let starts = body.basic_blocks.iter().map(|d| { let first = points; points += d.statements.len() + 1; first }).collect();
        let next = body.basic_blocks.indices().map(|b| View::CheckedNormal.successors(body, b).into_iter().collect()).collect();
        Self { tcx, body, steps, gone, starts, points, next, origins: RefCell::default() }
    }

    /// Whether a place's type can hold a loan that flows into these origins.
    fn can_hold(&self, p: &PlaceId, into: &BTreeSet<usize>) -> bool {
        !self.origins.borrow_mut().entry(p.clone()).or_insert_with(|| {
            let mut all = BTreeSet::new();
            if let Some(t) = type_of(self.tcx, self.body, p) { self.tcx.for_each_free_region(&t, |r| if r.is_var() { all.insert(r.as_var().as_usize()); }); }
            all
        }).is_disjoint(into)
    }

    /// Whether a type can have a reference to a place of this type in it. A
    /// loan of `q: &T` is only where a `&&T` can be: what `**` reads out of it
    /// is behind the `&`, and no loan of `q`. (Of any other type a part can
    /// be lent on, and what a type with a lifetime of its own has isn't known.)
    fn can_point_to(&self, held: Ty<'tcx>, lent: Ty<'tcx>) -> bool {
        let plain = |t| self.tcx.erase_and_anonymize_regions(t);
        if !matches!(lent.kind(), TyKind::Ref(_, _, rustc_middle::ty::Mutability::Not)) { return true; }
        match held.kind() {
            TyKind::Ref(_, to, _) | TyKind::RawPtr(to, _) => plain(*to) == plain(lent) || self.can_point_to(*to, lent),
            TyKind::Bool | TyKind::Char | TyKind::Int(_) | TyKind::Uint(_) | TyKind::Float(_) | TyKind::Str | TyKind::Never => false,
            TyKind::Adt(_, args) => args.iter().any(|a| a.as_region().is_some() || a.as_type().is_some_and(|t| self.can_point_to(t, lent))),
            TyKind::Tuple(all) => all.iter().any(|t| self.can_point_to(t, lent)),
            TyKind::Array(t, _) | TyKind::Slice(t) => self.can_point_to(*t, lent),
            _ => true,
        }
    }

    /// The places a reference goes into from the one it is stored in first. (It
    /// goes on only from where it is by then. `not`: not back into that one.)
    fn from(&self, first: PlaceId, at: Location, into: &BTreeSet<usize>, not: Option<&PlaceId>) -> Places {
        let mut met: Places = BTreeMap::from([(cut(first), BTreeSet::from([at]))]);
        let mut has: BTreeMap<PlaceId, Vec<bool>> = BTreeMap::new();
        loop {
            for p in met.keys() { if !has.contains_key(p) { has.insert(p.clone(), self.lasts(&met, p)); } }
            let mut new: Vec<(PlaceId, BTreeSet<Location>)> = Vec::new();
            for s in &self.steps {
                for (p, came) in &met {
                    let to = if is_part(&s.from, p) || s.whole && is_part(p, &s.from) { s.to.clone() }
                        else if is_part(p, &s.from) { below(&s.to, &p.projection[s.from.projection.len()..]) } else { continue };
                    if s.at.is_some_and(|l| !has[p][self.point(l)]) { continue; }
                    // (Two names of one place: not news where it is there already.)
                    let there = |l: &Location| met.keys().any(|m| (is_part(&to, m) || is_part(m, &to)) && has[m][self.point(*l)]);
                    let puts: BTreeSet<Location> = s.at.map_or_else(|| came.iter().filter(|l| !there(l)).copied().collect(), |at| BTreeSet::from([at]));
                    if puts.is_empty() || not.is_some_and(|n| is_part(&to, n) || is_part(n, &to)) { continue; }
                    if to.projection.len() < 12 && !met.iter().any(|(m, have)| is_part(&to, m) && puts.is_subset(have)) && self.can_hold(&to, into) { new.push((to, puts)); }
                }
            }
            if new.is_empty() { return met; }
            for (to, puts) in new {
                has.retain(|p, _| !is_part(p, &to) && !is_part(&to, p));
                met.entry(to).or_default().extend(puts);
            }
        }
    }

    fn point(&self, l: Location) -> usize { self.starts[l.block] + l.statement_index }

    /// The points before which a place has the reference: from where it is put
    /// in to where the place is moved away or gets a new value.
    fn lasts(&self, places: &Places, p: &PlaceId) -> Vec<bool> {
        let of = cut(p.clone());
        let puts: BTreeSet<Location> = places.iter().filter(|(m, _)| is_part(m, &of) || is_part(&of, m)).flat_map(|(_, l)| l.iter().copied()).collect();
        let next = |l: Location, work: &mut Vec<Location>| {
            if l.statement_index < self.body[l.block].statements.len() { work.push(l.successor_within_block()); }
            else { work.extend(self.next[l.block].iter().map(|b| b.start_location())); }
        };
        let (mut has, mut work) = (vec![false; self.points], Vec::new());
        for &l in &puts { next(l, &mut work); }
        while let Some(l) = work.pop() {
            if std::mem::replace(&mut has[self.point(l)], true) { continue; }
            if puts.contains(&l) || self.gone.get(&l).is_some_and(|g| g.iter().any(|w| is_part(p, w))) { continue; }
            next(l, &mut work);
        }
        has
    }
}

/// Each loan of a body by its number, and where its reference goes.
pub(super) struct Loans<'a, 'tcx> { bwf: &'a BodyWithBorrowckFacts<'tcx>, carried: Carried<'a, 'tcx>, flows: BTreeMap<usize, BTreeSet<usize>>, met: RefCell<BTreeMap<usize, Rc<Goes>>>, lasts: RefCell<BTreeMap<(usize, PlaceId), Rc<Vec<bool>>>> }

/// The origins a loan flows into, and the places its reference goes into.
struct Goes { into: BTreeSet<usize>, places: Places }

impl<'a, 'tcx> Loans<'a, 'tcx> {
    pub(super) fn new(tcx: TyCtxt<'tcx>, bwf: &'a BodyWithBorrowckFacts<'tcx>) -> Self {
        Self { bwf, carried: Carried::new(tcx, &bwf.body), flows: flows(bwf), met: RefCell::default(), lasts: RefCell::default() }
    }

    pub(super) fn data(&self, loan: usize) -> &'a BorrowData<'tcx> { &self.bwf.borrow_set.location_map()[loan] }

    pub(super) fn mutable(&self, loan: usize) -> bool { matches!(self.data(loan).kind(), BorrowKind::Mut { .. }) }

    pub(super) fn lent(&self, loan: usize) -> PlaceId { PlaceId::new(self.carried.tcx, self.data(loan).borrowed_place()) }

    fn goes(&self, loan: usize) -> Rc<Goes> {
        if let Some(goes) = self.met.borrow().get(&loan) { return Rc::clone(goes); }
        let borrow = self.data(loan);
        let into = reached(&self.flows, borrow.region().as_usize());
        let places = self.carried.from(PlaceId::new(self.carried.tcx, borrow.assigned_place()), borrow.reserve_location(), &into, None);
        let goes = Rc::new(Goes { into, places });
        self.met.borrow_mut().insert(loan, Rc::clone(&goes));
        goes
    }

    /// The part of a place that holds the loan: it or what it is in.
    /// (`timer.left` is a number: what is borrowed, `timer` holds.)
    pub(super) fn holder(&self, loan: usize, place: &PlaceId) -> Option<PlaceId> {
        self.part(&self.goes(loan), place)
    }

    fn part(&self, goes: &Goes, place: &PlaceId) -> Option<PlaceId> {
        (0..=place.projection.len()).rev().map(|n| PlaceId { local: place.local, projection: place.projection[..n].to_vec() })
            .find(|p| touches(&goes.places, p) && self.carried.can_hold(p, &goes.into))
    }

    /// Whether a place has the loan's reference at a point, before what is done
    /// there.
    pub(super) fn has(&self, loan: usize, place: &PlaceId, at: Location) -> bool {
        let goes = self.goes(loan);
        Rc::clone(self.lasts.borrow_mut().entry((loan, place.clone())).or_insert_with(|| Rc::new(self.carried.lasts(&goes.places, place))))[self.carried.point(at)]
    }

    /// Whether an instruction puts the loan's reference into a place.
    pub(super) fn gets(&self, loan: usize, place: &PlaceId, at: Location) -> bool {
        let of = cut(place.clone());
        self.goes(loan).places.iter().any(|(m, puts)| (is_part(m, &of) || is_part(&of, m)) && puts.contains(&at))
    }

    /// The columns that hold the loan: the parts, not the whole as well.
    pub(super) fn holders(&self, loan: usize, column: &dyn Fn(&PlaceId) -> Option<PlaceId>) -> BTreeSet<PlaceId> {
        let lent = self.lent(loan);
        let all = self.of(&self.goes(loan), &lent, column);
        // (By their lifetimes several can have it: those that by their types can, if there are any.)
        let ty = |p: &PlaceId| type_of(self.carried.tcx, self.carried.body, p);
        let can: BTreeSet<PlaceId> = all.iter().filter(|h| ty(h).zip(ty(&lent)).is_none_or(|(h, l)| self.carried.can_point_to(h, l))).cloned().collect();
        if can.is_empty() { all } else { can }
    }

    /// Where each of them gets it.
    pub(super) fn puts(&self, loan: usize, column: &dyn Fn(&PlaceId) -> Option<PlaceId>) -> Vec<(PlaceId, Location)> { self.into(&self.goes(loan), &self.holders(loan, column), column) }

    /// From one holder to another, and where: the reference of the one went
    /// into the other, not only both have one.
    pub(super) fn passes_on(&self, loan: usize, column: &dyn Fn(&PlaceId) -> Option<PlaceId>) -> Vec<(PlaceId, PlaceId, Location)> {
        self.on(&self.goes(loan), &self.holders(loan, column), column)
    }

    fn on(&self, goes: &Goes, by: &BTreeSet<PlaceId>, column: &dyn Fn(&PlaceId) -> Option<PlaceId>) -> Vec<(PlaceId, PlaceId, Location)> {
        if by.len() < 2 { return Vec::new(); }
        goes.places.iter().filter_map(|(p, l)| Some((p, column(&self.part(goes, p)?).filter(|c| by.contains(c))?, l))).flat_map(|(p, c, l)| l.iter().map(move |&l| (p, c.clone(), l))).flat_map(|(p, from, l)| {
            let next = Goes { places: self.carried.from(p.clone(), l, &goes.into, None), into: goes.into.clone() };
            self.into(&next, by, column).into_iter().filter(|(to, at)| *to != from && *at != l).map(|(to, at)| (from.clone(), to, at)).collect::<Vec<_>>()
        }).collect()
    }

    fn into(&self, goes: &Goes, by: &BTreeSet<PlaceId>, column: &dyn Fn(&PlaceId) -> Option<PlaceId>) -> Vec<(PlaceId, Location)> {
        goes.places.iter().filter_map(|(p, l)| Some((column(&self.part(goes, p)?).filter(|c| by.contains(c))?, l))).flat_map(|(c, l)| l.iter().map(move |&l| (c.clone(), l))).collect()
    }

    /// What is borrowed that is no loan, being behind a `&` already, and the
    /// columns it goes to: each `&` that a column has and passes on, and each
    /// part of what one is to.
    pub(super) fn passed(&self, column: &dyn Fn(&PlaceId) -> Option<PlaceId>) -> Vec<Held> {
        let (tcx, body) = (self.carried.tcx, self.carried.body);
        self.carried.steps.iter().filter_map(|s| {
            let made = s.at?;
            let lender = column(&s.from)?;
            let new = body[made.block].statements.get(made.statement_index).and_then(|x| match &x.kind { StatementKind::Assign(a) => match a.1 { Rvalue::Ref(r, BorrowKind::Shared, _) => Some(r), _ => None }, _ => None });
            let region = match type_of(tcx, body, &lender)?.kind() {
                TyKind::Ref(r, _, rustc_middle::ty::Mutability::Not) => *r,
                _ => new.filter(|_| !self.bwf.borrow_set.location_map().contains_key(&made))?,
            };
            let into = reached(&self.flows, region.is_var().then(|| region.as_var().as_usize())?);
            if !self.carried.can_hold(&s.to, &into) { return None; }
            let mut goes = Goes { places: self.carried.from(s.to.clone(), made, &into, Some(&lender)), into };
            // (Lent to a call as `&q`: that this puts what `q` has into something
            // else it was given, only its lifetimes allow.)
            if s.whole && s.from == lender && new.is_some() && type_of(tcx, body, &lender).is_some_and(|t| t.is_ref()) {
                for (p, puts) in &mut goes.places { puts.retain(|l| *l == made || l.statement_index < body[l.block].statements.len() || matches!(&body[l.block].terminator().kind, TerminatorKind::Call { destination, .. } if destination.local == p.local)); }
                goes.places.retain(|_, puts| !puts.is_empty());
            }
            let by = self.of(&goes, &lender, column);
            Some(Held { loan: None, made, mutable: false, puts: self.into(&goes, &by, column), on: self.on(&goes, &by, column), by, lender })
        }).collect()
    }

    fn of(&self, goes: &Goes, lent: &PlaceId, column: &dyn Fn(&PlaceId) -> Option<PlaceId>) -> BTreeSet<PlaceId> {
        let holder = |p: &PlaceId| self.part(goes, p);
        let all: BTreeSet<PlaceId> = goes.places.keys().filter_map(|p| column(&holder(p)?)).filter(|h| !is_part(h, lent) && !is_part(lent, h)).collect();
        all.iter().filter(|h| !all.iter().any(|p| p != *h && is_part(p, h))).cloned().collect()
    }
}

/// Whether a place holds something of one of these, or is in one.
fn touches(places: &Places, p: &PlaceId) -> bool {
    let p = cut(p.clone());
    let same = |l: Local| PlaceId { local: l, projection: Vec::new() }..;
    places.range(same(p.local)).map(|m| m.0).take_while(|m| m.local == p.local).any(|m| is_part(m, &p) || is_part(&p, m))
}
