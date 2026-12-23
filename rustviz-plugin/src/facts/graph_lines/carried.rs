//! Into which places a loan goes, by following the reference itself: from
//! place to place, into a part of a new value, into a call and out of it, or
//! into what a call has by `&mut` (`list.push(&x)`). Types only limit it: two
//! fields of one lifetime can each hold the loan, but only one got it.
use crate::facts::left::{is_part, type_of};
use crate::facts::schema::{EndProjection, PlaceId};
use super::barred::{flows, reached};
use rustc_borrowck::consumers::{BodyWithBorrowckFacts, BorrowData};
use rustc_middle::mir::{AggregateKind, Body, BorrowKind, Local, Operand, Place, Rvalue, StatementKind, TerminatorKind};
use rustc_middle::ty::{Ty, TyCtxt, TyKind};
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

/// One way a value goes. (`whole`: what arrives is made of what left, not the
/// same value: a call's result, a reference.)
struct Step { from: PlaceId, to: PlaceId, whole: bool }

/// Where a body's values go, whatever the path.
struct Carried<'a, 'tcx> { tcx: TyCtxt<'tcx>, body: &'a Body<'tcx>, steps: Vec<Step>, origins: RefCell<BTreeMap<PlaceId, BTreeSet<usize>>> }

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
        for data in body.basic_blocks.iter() {
            for s in &data.statements {
                let StatementKind::Assign(a) = &s.kind else { continue };
                let to = id(a.0);
                match &a.1 {
                    Rvalue::Ref(_, _, p) | Rvalue::RawPtr(_, p) => {
                        let what = id(*p);
                        // (What is put in through the reference is in there.)
                        steps.push(Step { from: below(&to, &[EndProjection::Deref]), to: what.clone(), whole: false });
                        steps.push(Step { from: what, to, whole: true });
                    }
                    Rvalue::Aggregate(kind, parts) => for (i, from) in parts.iter().enumerate().filter_map(|(i, o)| Some((i, of(o)?))) {
                        let (to, whole) = match &**kind {
                            AggregateKind::Adt(def, v, ..) if tcx.adt_def(*def).is_enum() => (below(&to, &[EndProjection::Downcast(v.index()), EndProjection::Field(i)]), false),
                            AggregateKind::Adt(..) | AggregateKind::Tuple | AggregateKind::Closure(..) => (below(&to, &[EndProjection::Field(i)]), false),
                            _ => (to.clone(), true),
                        };
                        steps.push(Step { from, to, whole });
                    },
                    Rvalue::Use(o, ..) | Rvalue::Cast(_, o, _) | Rvalue::Repeat(o, _) => if let Some(from) = of(o) { steps.push(Step { from, to, whole: false }); },
                    Rvalue::CopyForDeref(p) => steps.push(Step { from: id(*p), to, whole: false }),
                    _ => {}
                }
            }
            let TerminatorKind::Call { args, destination, .. } = &data.terminator().kind else { continue };
            let args: Vec<PlaceId> = args.iter().filter_map(|a| of(&a.node)).collect();
            for (i, from) in args.iter().enumerate() {
                steps.push(Step { from: from.clone(), to: id(*destination), whole: true });
                for (_, by) in args.iter().enumerate().filter(|(j, _)| *j != i) {
                    for to in reaches(tcx, body, by) { steps.push(Step { from: from.clone(), to, whole: true }); }
                }
            }
        }
        // (Two `&mut` one of which came from the other are to one place.)
        let same: Vec<Step> = steps.iter().filter(|s| !s.whole && type_of(tcx, body, &s.from).is_some_and(|t| t.is_mutable_ptr()))
            .map(|s| Step { from: below(&s.to, &[EndProjection::Deref]), to: below(&s.from, &[EndProjection::Deref]), whole: false }).collect();
        steps.extend(same);
        Self { tcx, body, steps, origins: RefCell::default() }
    }

    /// Whether a place's type can hold a loan that flows into these origins.
    fn can_hold(&self, p: &PlaceId, into: &BTreeSet<usize>) -> bool {
        !self.origins.borrow_mut().entry(p.clone()).or_insert_with(|| {
            let mut all = BTreeSet::new();
            if let Some(t) = type_of(self.tcx, self.body, p) { self.tcx.for_each_free_region(&t, |r| if r.is_var() { all.insert(r.as_var().as_usize()); }); }
            all
        }).is_disjoint(into)
    }

    /// The places a reference goes into from the one it is stored in first.
    fn from(&self, first: PlaceId, into: &BTreeSet<usize>) -> BTreeSet<PlaceId> {
        let mut met = BTreeSet::from([cut(first)]);
        loop {
            let mut new = Vec::new();
            for s in &self.steps {
                for p in &met {
                    let to = if is_part(&s.from, p) || s.whole && is_part(p, &s.from) { s.to.clone() }
                        else if is_part(p, &s.from) { below(&s.to, &p.projection[s.from.projection.len()..]) } else { continue };
                    if to.projection.len() < 12 && !met.iter().any(|m| is_part(&to, m)) && self.can_hold(&to, into) { new.push(to); }
                }
            }
            if new.is_empty() { return met; }
            met.extend(new);
        }
    }
}

/// Each loan of a body by its number, and where its reference goes.
pub(super) struct Loans<'a, 'tcx> { bwf: &'a BodyWithBorrowckFacts<'tcx>, carried: Carried<'a, 'tcx>, flows: BTreeMap<usize, BTreeSet<usize>>, met: RefCell<BTreeMap<usize, Rc<Goes>>> }

/// The origins a loan flows into, and the places its reference goes into.
struct Goes { into: BTreeSet<usize>, places: BTreeSet<PlaceId> }

impl<'a, 'tcx> Loans<'a, 'tcx> {
    pub(super) fn new(tcx: TyCtxt<'tcx>, bwf: &'a BodyWithBorrowckFacts<'tcx>) -> Self {
        Self { bwf, carried: Carried::new(tcx, &bwf.body), flows: flows(bwf), met: RefCell::default() }
    }

    pub(super) fn data(&self, loan: usize) -> &'a BorrowData<'tcx> { &self.bwf.borrow_set.location_map()[loan] }

    pub(super) fn mutable(&self, loan: usize) -> bool { matches!(self.data(loan).kind(), BorrowKind::Mut { .. }) }

    pub(super) fn lent(&self, loan: usize) -> PlaceId { PlaceId::new(self.carried.tcx, self.data(loan).borrowed_place()) }

    fn goes(&self, loan: usize) -> Rc<Goes> {
        if let Some(goes) = self.met.borrow().get(&loan) { return Rc::clone(goes); }
        let borrow = self.data(loan);
        let into = reached(&self.flows, borrow.region().as_usize());
        let places = self.carried.from(PlaceId::new(self.carried.tcx, borrow.assigned_place()), &into);
        let goes = Rc::new(Goes { into, places });
        self.met.borrow_mut().insert(loan, Rc::clone(&goes));
        goes
    }

    /// The part of a place that holds the loan: it or what it is in.
    /// (`timer.left` is a number: what is borrowed, `timer` holds.)
    pub(super) fn holder(&self, loan: usize, place: &PlaceId) -> Option<PlaceId> {
        let goes = self.goes(loan);
        (0..=place.projection.len()).rev().map(|n| PlaceId { local: place.local, projection: place.projection[..n].to_vec() })
            .find(|p| touches(&goes.places, p) && self.carried.can_hold(p, &goes.into))
    }

    /// The columns that hold the loan: the parts, not the whole as well.
    pub(super) fn holders(&self, loan: usize, column: &dyn Fn(&PlaceId) -> Option<PlaceId>) -> BTreeSet<PlaceId> {
        let lent = self.lent(loan);
        let all: BTreeSet<PlaceId> = self.goes(loan).places.iter().filter_map(|p| column(&self.holder(loan, p)?)).filter(|h| !is_part(h, &lent) && !is_part(&lent, h)).collect();
        all.iter().filter(|h| !all.iter().any(|p| p != *h && is_part(p, h))).cloned().collect()
    }
}

/// Whether a place holds something of one of these, or is in one.
fn touches(places: &BTreeSet<PlaceId>, p: &PlaceId) -> bool {
    let p = cut(p.clone());
    let same = |l: Local| PlaceId { local: l, projection: Vec::new() }..;
    places.range(same(p.local)).take_while(|m| m.local == p.local).any(|m| is_part(m, &p) || is_part(&p, m))
}
