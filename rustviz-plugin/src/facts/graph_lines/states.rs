//! What a place holds on each edge, straight from rustc: what is initialized
//! (its two dataflows), whether a use may still come, what is lent (the borrow
//! set), whether a use would be refused (`barred`). Nothing here knows today's
//! drawing or its tables.
use super::barred::Barred;
use crate::facts::left::{is_part, type_of, walk, Left, Parts, ToDrop, GONE, OTHER, THERE};
use super::lines::State;
use crate::facts::graph::View;
use crate::facts::marks::Gone;
use crate::facts::schema::{EndProjection, PlaceId, SegmentPoint};
use rustc_borrowck::consumers::{BodyWithBorrowckFacts, Borrows, TwoPhaseActivation};
use rustc_index::{bit_set::DenseBitSet, IndexVec};
use rustc_middle::mir::visit::{MutatingUseContext, NonMutatingUseContext, PlaceContext, Visitor};
use rustc_middle::mir::{BasicBlock, BindingForm, Body, BorrowKind, FakeReadCause, Local, LocalInfo, Location, Operand, Place, ProjectionElem, RETURN_PLACE, Rvalue, Statement, StatementKind, TerminatorKind};
use rustc_middle::ty::{TyCtxt, TyKind};
use rustc_mir_dataflow::move_paths::{InitLocation, MoveData, MovePathIndex};
use rustc_mir_dataflow::Analysis;
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

/// One edge's place in MIR.
#[derive(Clone, Copy)]
pub(super) struct Point {
    pub at: SegmentPoint,
    /// The edge is a call's own, from where its arguments are done to its
    /// end: the call.
    pub during: Option<Location>,
    /// The node it leaves.
    pub from: usize,
}

// ---------------------------------------------------------------- places

/// The references a place is reached through: each as a place of its own.
fn through<'tcx>(tcx: TyCtxt<'tcx>, body: &Body<'tcx>, place: &PlaceId) -> Vec<PlaceId> {
    let mut out = Vec::new();
    walk(tcx, body, place, &mut |i, ty| if ty.is_ref() && matches!(place.projection[i], EndProjection::Deref) {
        out.push(PlaceId { local: place.local, projection: place.projection[..i].to_vec() });
    });
    out
}

/// Whether the place can be changed when nothing restricts it. (A `&` keeps
/// today's look: what it points to is read only.)
pub(super) fn writable<'tcx>(tcx: TyCtxt<'tcx>, body: &Body<'tcx>, place: &PlaceId) -> bool {
    let mut can = body.local_decls[place.local].mutability.is_mut();
    let ty = walk(tcx, body, place, &mut |i, ty| if let (TyKind::Ref(_, _, m), EndProjection::Deref) = (ty.kind(), &place.projection[i]) { can = m.is_mut(); });
    match ty.map(|t| t.kind()) { Some(TyKind::Ref(_, _, m)) if m.is_mut() => true, _ => can }
}

// ---------------------------------------------------------------- events

/// What code does to a place.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Act { Copy, Move, Borrow, Store, Test }

#[derive(Clone)]
pub(super) struct Access { pub place: PlaceId, pub at: Location, pub act: Act }

/// What a guard's own names stand for. While a guard runs, rustc has each
/// name of the arm's pattern be a reference: to the binding, if that is a
/// reference itself, else into the value, whose binding is made after the
/// guard.
pub(super) struct Guards {
    /// The reference, and the binding it stands for.
    names: BTreeMap<Local, Local>,
    /// Where a binding that is made later can be read already.
    pub begins: Vec<(Local, Location)>,
    /// Per such binding, the points from there until it is made, or the
    /// guard has failed.
    there: BTreeMap<Local, BTreeSet<Location>>,
    /// Where they are made. (Not a new value: the same goes on.)
    made: BTreeSet<Location>,
}

impl Guards {
    /// What a place is that a guard names: the binding, if it reads through its
    /// own reference to it.
    pub(super) fn stands_for(&self, p: PlaceId) -> PlaceId {
        match (self.names.get(&p.local), p.projection.split_first()) { (Some(&local), Some((EndProjection::Deref, rest))) => PlaceId { local, projection: rest.to_vec() }, _ => p }
    }

    pub(super) fn new(body: &Body<'_>) -> Guards {
        let names: BTreeMap<Local, Local> = body.local_decls.iter_enumerated().filter_map(|(l, d)| match d.local_info() {
            LocalInfo::User(BindingForm::RefForGuard(of)) => Some((l, *of)),
            _ => None,
        }).collect();
        let mut out = Guards { names, begins: Vec::new(), there: BTreeMap::new(), made: BTreeSet::new() };
        for (block, data) in body.basic_blocks.iter_enumerated() {
            for (statement_index, s) in data.statements.iter().enumerate() {
                let StatementKind::Assign(a) = &s.kind else { continue };
                let Some((&name, &of)) = a.0.as_local().and_then(|l| out.names.get_key_value(&l)) else { continue };
                if matches!(&a.1, Rvalue::Ref(_, _, p) if p.as_local() == Some(of)) { continue; }
                let first = Location { block, statement_index };
                out.begins.push((of, first));
                let there = out.there.entry(of).or_default();
                let mut work = vec![first];
                while let Some(at) = work.pop() {
                    match body[at.block].statements.get(at.statement_index).map(|s| &s.kind) {
                        Some(StatementKind::Assign(a)) if a.0.as_local() == Some(of) => { out.made.insert(at); continue; }
                        Some(StatementKind::StorageDead(l)) if *l == name => continue,
                        _ => {}
                    }
                    if !there.insert(at) { continue; }
                    if at.statement_index < body[at.block].statements.len() { work.push(at.successor_within_block()); }
                    else { work.extend(View::CheckedNormal.successors(body, at.block).into_iter().map(|b| b.start_location())); }
                }
            }
        }
        out
    }
}

/// The references no one named, each with the one place it is made from. What
/// is reached through one is that place. (`match &self.from { File(p) => .. }`
/// borrows from `self.from` in the arm, through the reference it tests.)
pub(super) fn unnamed<'tcx>(tcx: TyCtxt<'tcx>, body: &Body<'tcx>) -> BTreeMap<Local, PlaceId> {
    let mut made: BTreeMap<Local, Vec<Option<PlaceId>>> = BTreeMap::new();
    for data in body.basic_blocks.iter() {
        for s in &data.statements {
            let StatementKind::Assign(a) = &s.kind else { continue };
            let Some(l) = a.0.as_local().filter(|&l| !body.local_decls[l].is_user_variable() && l.index() > body.arg_count && l != RETURN_PLACE) else { continue };
            made.entry(l).or_default().push(match &a.1 {
                Rvalue::Ref(_, kind, p) if !matches!(kind, BorrowKind::Fake(_)) => Some(PlaceId::new(tcx, *p)),
                // (A variable's reference that is moved out goes on without it.)
                Rvalue::Use(Operand::Move(p)) if body.local_decls[p.local].is_user_variable() => None,
                Rvalue::CopyForDeref(p) | Rvalue::Use(Operand::Copy(p) | Operand::Move(p)) if a.0.ty(body, tcx).ty.is_ref() => {
                    let mut p = PlaceId::new(tcx, *p);
                    p.projection.push(EndProjection::Deref);
                    Some(p)
                }
                _ => None,
            });
        }
        if let TerminatorKind::Call { destination, .. } = &data.terminator().kind { if let Some(l) = destination.as_local() { made.entry(l).or_default().push(None); } }
    }
    made.into_iter().filter_map(|(l, m)| match m.as_slice() { [Some(p)] => Some((l, p.clone())), _ => None }).collect()
}

/// A place with the references no one named followed.
pub(super) fn behind(names: &BTreeMap<Local, PlaceId>, place: PlaceId) -> PlaceId {
    let mut place = place;
    // (In a loop they can be made from each other.)
    for _ in 0..16 {
        let (Some(EndProjection::Deref), Some(of)) = (place.projection.first(), names.get(&place.local)) else { break };
        place = PlaceId { local: of.local, projection: [&of.projection, &place.projection[1..]].concat() };
    }
    place
}

/// What a `match` with several arms looks at, where it is written. (The
/// comparisons can be written further down, at the arms.)
pub(crate) fn looked_at<'tcx>(body: &Body<'tcx>, at: Location) -> Option<Place<'tcx>> {
    let data = &body[at.block];
    let Some(StatementKind::PlaceMention(place)) = data.statements.get(at.statement_index).map(|s| &s.kind) else { return None };
    matches!(data.terminator().kind, TerminatorKind::SwitchInt { .. } | TerminatorKind::FalseEdge { .. }).then_some(**place)
}

struct Accesses<'a, 'tcx> { tcx: TyCtxt<'tcx>, body: &'a Body<'tcx>, guards: &'a Guards, unnamed: BTreeMap<Local, PlaceId>, found: Vec<Access> }

impl<'tcx> Visitor<'tcx> for Accesses<'_, 'tcx> {
    fn visit_statement(&mut self, s: &Statement<'tcx>, at: Location) {
        // (rustc's own notes do nothing to a place.)
        if let StatementKind::Assign(a) = &s.kind {
            // (A guard's name for a binding that is there: rustc's own too.)
            if let (Some(of), Rvalue::Ref(_, _, p)) = (a.0.as_local().and_then(|l| self.guards.names.get(&l)), &a.1) { if p.as_local() == Some(*of) { return; } }
        }
        if matches!(s.kind, StatementKind::Assign(_) | StatementKind::Intrinsic(_)) { self.super_statement(s, at); }
        if let Some(place) = looked_at(self.body, at) { self.visit_place(&place, PlaceContext::NonMutatingUse(NonMutatingUseContext::Inspect), at); }
    }
    fn visit_place(&mut self, place: &Place<'tcx>, context: PlaceContext, at: Location) {
        use NonMutatingUseContext as Read;
        let act = match context {
            PlaceContext::NonMutatingUse(Read::Move) if !self.tcx.type_is_copy_modulo_regions(self.body.typing_env(self.tcx),
                self.tcx.erase_and_anonymize_regions(place.ty(self.body, self.tcx).ty)) => Some(Act::Move),
            PlaceContext::NonMutatingUse(Read::Copy | Read::Move) => Some(Act::Copy),
            PlaceContext::NonMutatingUse(Read::SharedBorrow | Read::RawBorrow) => Some(Act::Borrow),
            PlaceContext::NonMutatingUse(Read::Inspect) => Some(Act::Test),
            PlaceContext::MutatingUse(MutatingUseContext::Borrow | MutatingUseContext::RawBorrow) => Some(Act::Borrow),
            PlaceContext::MutatingUse(MutatingUseContext::Store | MutatingUseContext::Call | MutatingUseContext::AsmOutput) => Some(Act::Store),
            _ => None,
        };
        if let Some(act) = act {
            let mut place = behind(&self.unnamed, PlaceId::new(self.tcx, *place));
            // (What a guard reads through its name for a binding is the binding.)
            if let (Some(&of), Some(EndProjection::Deref)) = (self.guards.names.get(&place.local), place.projection.first()) {
                place = PlaceId { local: of, projection: place.projection.split_off(1) };
            }
            self.found.push(Access { place, at, act });
        }
        for step in place.projection {
            if let ProjectionElem::Index(l) = step { self.found.push(Access { place: PlaceId { local: l, projection: Vec::new() }, at, act: Act::Copy }); }
        }
    }
}

/// Every place the body's code touches, exactly.
pub(super) fn accesses<'tcx>(tcx: TyCtxt<'tcx>, body: &Body<'tcx>, guards: &Guards) -> Vec<Access> {
    let mut out = Accesses { tcx, body, guards, unnamed: unnamed(tcx, body), found: Vec::new() };
    for (b, data) in body.basic_blocks.iter_enumerated().filter(|(_, d)| !d.is_cleanup) { out.visit_basic_block_data(b, data); }
    out.found
}

// ---------------------------------------------------------------- states

/// A value made for a part of a struct or tuple that is put together later:
/// the part, the point that makes it, and the points from there on. (What
/// is written as a constant has no point in MIR: its node stands for it.)
pub(super) struct Made { pub place: PlaceId, pub at: Option<Location>, pub node: Option<usize>, pub after: BTreeSet<Location> }

pub(super) struct States<'a, 'tcx> {
    tcx: TyCtxt<'tcx>,
    body: &'a Body<'tcx>,
    accesses: &'a [Access],
    guards: &'a Guards,
    walk: Left<'a, 'tcx>,
    /// Per edge, and before the first point: what is left of each value when
    /// the program runs, and what the borrow checker reckons is left. (It
    /// counts code that never runs.)
    left: Vec<Parts>,
    counted: Vec<Parts>,
    first: Parts,
    /// The blocks that run, each with those after it; and what each way brings
    /// of a variable.
    after: BTreeMap<BasicBlock, Vec<BasicBlock>>,
    each: RefCell<BTreeMap<Local, crate::facts::left::Each>>,
    exists: BTreeMap<Local, BTreeSet<Location>>,
    reads: BTreeSet<(Local, Location)>,
    loans: Vec<Rc<Vec<(usize, PlaceId, bool)>>>,
    pub made: Vec<Made>,
    barred: Barred,
    /// The ends of the blocks before each block.
    before: BTreeMap<BasicBlock, Vec<Location>>,
    /// Where a drop may look at what a variable borrows.
    drops: Vec<(Local, Location)>,
    /// Per variable, the points a use of its present value may still follow.
    used: RefCell<BTreeMap<(Local, bool), BTreeSet<Location>>>,
    /// The moves out of each variable, in their order, with the points each reaches.
    moved: BTreeMap<Local, Vec<(Gone, DenseBitSet<usize>)>>,
    /// The number of each block's first point.
    first_of: IndexVec<BasicBlock, usize>,
}

impl<'a, 'tcx> States<'a, 'tcx> {
    pub(super) fn new(tcx: TyCtxt<'tcx>, bwf: &'a BodyWithBorrowckFacts<'tcx>, moves: &'a MoveData<'tcx>, next: &dyn Fn(BasicBlock) -> Vec<BasicBlock>, dead: &BTreeSet<BasicBlock>, accesses: &'a [Access], guards: &'a Guards, points: &[Point], made: Vec<Made>, barred: Barred) -> Self {
        let body = &bwf.body;
        let mut before: BTreeMap<BasicBlock, Vec<Location>> = BTreeMap::new();
        for &b in &View::CheckedNormal.visible(body) {
            for to in View::CheckedNormal.successors(body, b) { before.entry(to).or_default().push(body.terminator_loc(b)); }
        }
        let mut drops = Vec::new();
        if let Some(facts) = bwf.input_facts.as_ref() {
            let looks: BTreeSet<Local> = facts.drop_of_var_derefs_origin.iter().map(|x| x.0).collect();
            for (b, data) in body.basic_blocks.iter_enumerated() {
                if let TerminatorKind::Drop { place, .. } = &data.terminator().kind { if looks.contains(&place.local) { drops.push((place.local, body.terminator_loc(b))); } }
            }
        }
        let on = |left: &Left<'a, 'tcx>, p: &Point| match (p.during, p.at) {
            (Some(call), _) => left.before(call),
            (_, SegmentPoint::Before(l) | SegmentPoint::After(l)) => left.before(l),
            (_, SegmentPoint::Edge { from, to }) if to == from.successor_within_block() => left.after(from),
            (_, SegmentPoint::Edge { from, to }) => left.along(from, to.block),
        };
        let all = Left::new(tcx, body, moves, next);
        let counted: Vec<Parts> = points.iter().map(|p| on(&all, p)).collect();
        // (Code that never runs is shown as if it did: there both are one.)
        let runs = Left::new(tcx, body, moves, &|b| if dead.contains(&b) { Vec::new() } else { next(b).into_iter().filter(|to| !dead.contains(to)).collect() });
        let unrun = |p: &Point| match p.at {
            SegmentPoint::Edge { from, to } => dead.contains(&from.block) || dead.contains(&to.block),
            SegmentPoint::Before(l) | SegmentPoint::After(l) => dead.contains(&l.block),
        };
        let first_of = body.basic_blocks.iter().scan(0, |n, d| { let first = *n; *n += d.statements.len() + 1; Some(first) }).collect();
        States {
            left: points.iter().zip(&counted).map(|(p, all)| if unrun(p) { all.clone() } else { on(&runs, p) }).collect(),
            counted,
            after: body.basic_blocks.indices().filter(|b| !dead.contains(b)).map(|b| (b, next(b).into_iter().filter(|to| !dead.contains(to)).collect())).collect(),
            each: RefCell::default(),
            first: runs.before(Location::START),
            walk: runs,
            tcx, body, accesses, guards, before, made, barred, drops,
            exists: existence(body),
            reads: body.basic_blocks.iter_enumerated().flat_map(|(block, data)| data.statements.iter().enumerate()
                .filter_map(move |(statement_index, s)| match &s.kind {
                    StatementKind::FakeRead(r) if matches!(r.0, FakeReadCause::ForLet(_)) => Some((r.1.as_local()?, Location { block, statement_index })),
                    _ => None,
                })).collect(),
            loans: loans(tcx, bwf, points),
            used: RefCell::default(),
            moved: moved(tcx, body, moves, &first_of),
            first_of,
        }
    }

    /// Whether a variable is still used before it gets a new value: it, a part
    /// of it, or what it points to. (The Book: a reference lasts through the
    /// last time it is used. rustc asks it of the variable as a whole, so all
    /// references in one variable last as long. What was reborrowed through a
    /// `&mut` is a loan of its own.) What a guard only reads is also still
    /// wanted while the guard can succeed: then the binding is made.
    pub(super) fn in_use(&self, local: Local, point: Point, guard: bool) -> bool {
        let at = point.during.unwrap_or(match point.at { SegmentPoint::Edge { to, .. } => to, SegmentPoint::Before(l) | SegmentPoint::After(l) => l });
        self.used.borrow_mut().entry((local, guard)).or_insert_with(|| {
            let whole = |a: &Access| a.act == Act::Store && a.place.projection.is_empty() && !self.guards.made.contains(&a.at);
            let of = || self.accesses.iter().filter(|a| a.place.local == local);
            let mut uses: Vec<Location> = of().filter(|a| !whole(a)).map(|a| a.at).chain(self.drops.iter().filter(|d| d.0 == local).map(|d| d.1)).collect();
            if guard { uses.extend(of().map(|a| a.at).filter(|at| self.guards.made.contains(at))); }
            // (What a function returns is used by its caller.)
            if local == RETURN_PLACE {
                uses.extend(self.body.basic_blocks.iter_enumerated().filter(|(_, d)| matches!(d.terminator().kind, TerminatorKind::Return)).map(|(b, _)| self.body.terminator_loc(b)));
            }
            let begins = self.guards.begins.iter().filter(|b| b.0 == local).map(|b| b.1);
            leading_to(&self.before, uses, &of().filter(|a| whole(a)).map(|a| a.at).chain(begins).collect())
        }).contains(&at)
    }

    fn is_ref(&self, place: &PlaceId) -> bool { type_of(self.tcx, self.body, place).is_some_and(|t| t.is_ref()) }

    /// The points where an edge starts: one, or the ends of the blocks before.
    fn starts(&self, at: SegmentPoint) -> Vec<Location> {
        match at {
            SegmentPoint::Edge { from, .. } => vec![from],
            SegmentPoint::Before(l) | SegmentPoint::After(l) => self.before.get(&l.block).cloned().unwrap_or_default(),
        }
    }

    /// The loans on an edge that restrict a place.
    fn lent<'b>(&'b self, place: &'b PlaceId, edge: usize) -> impl Iterator<Item = &'b (usize, PlaceId, bool)> {
        self.loans.get(edge).into_iter().flat_map(|l| l.iter()).filter(move |(_, lent, _)| is_part(lent, place) || is_part(place, lent))
    }

    /// The loans behind what `of` says: the loan, whether nothing else may use
    /// what it lends, and what came in its way if the place is refused.
    pub(super) fn because(&self, place: &PlaceId, edge: usize, point: Point, state: &str) -> BTreeSet<(usize, bool, Option<Location>)> {
        if state == "barred" {
            let of = self.barred.get(&place.local);
            return self.starts(point.at).iter().filter_map(|p| of?.get(p)).flatten().map(|&(l, by)| (l, false, Some(by))).collect();
        }
        if !state.contains('+') { return BTreeSet::new(); }
        self.lent(place, edge).map(|l| (l.0, l.2, None)).collect()
    }

    /// The moves out of a place, a part of it or what it is a part of that
    /// reach a point: nothing on some way there gives it a new value.
    pub(super) fn taken(&self, place: &PlaceId, point: Point) -> Vec<Gone> {
        let here = point.during.unwrap_or(match point.at { SegmentPoint::Edge { to, .. } => to, SegmentPoint::Before(l) | SegmentPoint::After(l) => l });
        self.moved.get(&place.local).into_iter().flatten().filter(|(g, reach)| (is_part(&g.place, place) || is_part(place, &g.place)) && reach.contains(self.first_of[here.block] + here.statement_index)).map(|(g, _)| g.clone()).collect()
    }

    /// Whether a place surely holds a `None` before an instruction.
    pub(super) fn empty_before(&self, place: &PlaceId, at: Location) -> bool {
        self.walk.empty_before(place, at, &|b| self.after.iter().filter(|(_, to)| to.contains(&b)).map(|(a, _)| *a).collect())
    }

    /// What a drop of the place finds at an edge, on each way that comes there.
    pub(super) fn to_drop(&self, place: &PlaceId, edge: usize, point: Option<Point>) -> BTreeSet<(ToDrop, bool)> {
        let together = || BTreeSet::from([(self.walk.to_drop(place, self.left.get(edge).unwrap_or(&self.first)), true)]);
        let Some(point) = point else { return together() };
        let at = point.during.map_or(point.at, SegmentPoint::Before);
        // (On code that never runs no way comes.)
        let block = match at { SegmentPoint::Edge { from, .. } => from.block, SegmentPoint::Before(l) | SegmentPoint::After(l) => l.block };
        if !self.after.contains_key(&block) { return together(); }
        let next = |b: BasicBlock| self.after.get(&b).cloned().unwrap_or_default();
        self.walk.finds(place, self.each.borrow_mut().entry(place.local).or_insert_with(|| self.walk.each(place.local, &next)), at)
    }

    /// What is asked of a place on every edge, and doesn't depend on it.
    pub(super) fn look(&self, place: &PlaceId) -> Look {
        let is_ref = self.is_ref(place);
        Look { place: place.clone(), is_ref, by_reference: is_ref || !through(self.tcx, self.body, place).is_empty(), moved: self.walk.paths_of(place.local), last: RefCell::default() }
    }

    /// Each part as it is, and as the borrow checker counts it. (0: a part
    /// of a variant it isn't, which says nothing about it.)
    fn parts(&self, look: &Look, edge: usize) -> Rc<Vec<(u8, u8)>> {
        let (left, counted) = (self.left.get(edge).unwrap_or(&self.first), self.counted.get(edge).unwrap_or(&self.first));
        // (Few edges change anything about one variable.)
        let now = || look.moved.iter().flat_map(|&p| [left[p], counted[p]]);
        if let Some((bits, parts)) = &*look.last.borrow() { if bits.iter().copied().eq(now()) { return parts.clone(); } }
        let of = |bits: &Parts| self.walk.parts(&look.place, bits).into_iter().map(|p| p.0).collect::<Vec<u8>>();
        let mut parts: Vec<(u8, u8)> = of(left).into_iter().zip(of(counted)).collect();
        parts.retain(|p| p.0 != 0);
        let parts = Rc::new(parts);
        *look.last.borrow_mut() = Some((now().collect(), parts.clone()));
        parts
    }

    /// A reference that isn't needed any more, but is there and could be used:
    /// its line has ended, its value hasn't.
    pub(super) fn idle(&self, look: &Look, edge: usize, point: Point) -> bool {
        let parts = self.parts(look, edge);
        look.is_ref && !parts.is_empty() && parts.iter().all(|p| p.0 & THERE != 0 && (p.0 | p.1) & GONE == 0) && !self.in_use(look.place.local, point, false)
            && !self.barred.get(&look.place.local).is_some_and(|b| self.starts(point.at).iter().any(|p| b.contains_key(p)))
            && self.exists.get(&look.place.local).is_none_or(|there| there.contains(&match point.at { SegmentPoint::Edge { from, .. } => from, SegmentPoint::Before(l) | SegmentPoint::After(l) => l }))
    }

    /// What a place shows on an edge.
    pub(super) fn of(&self, look: &Look, edge: usize, point: Point) -> State {
        crate::work::work(crate::work::Work::Line, 1);
        let (at, place) = (point.at, &look.place);
        let parts = self.parts(look, edge);
        let there = |p: &(u8, u8)| p.0 & (THERE | OTHER) != 0;
        // (What rustc counts as gone can't be used, there or not.)
        let gone = |p: &(u8, u8)| (p.0 | p.1) & GONE != 0;
        // The points where an edge starts: one, or the ends of the blocks before.
        let after = |points: &BTreeSet<Location>| self.starts(at).iter().any(|p| points.contains(p));
        // A guard reads it already. (The value is still where it was.)
        let guarded = self.guards.there.get(&place.local).is_some_and(after);
        if guarded { return if self.in_use(place.local, point, !look.is_ref) { State::of("read+shared") } else { State::NOTHING }; }
        if !parts.iter().any(there) {
            // Its value is made already, but the whole it goes into isn't yet.
            let coming = self.made.iter().any(|m| is_part(place, &m.place) && (m.node == Some(point.from) || match at {
                SegmentPoint::Edge { from, .. } => m.after.contains(&from),
                SegmentPoint::Before(l) | SegmentPoint::After(l) => m.after.contains(&l) && Some(l) != m.at,
            }));
            return if coming { State::of("soon") } else { State::NOTHING };
        }
        // (What restricts a part restricts the whole.)
        let (mut lent, mut alone) = (false, false);
        for (_, _, exclusive) in self.lent(place, edge) { lent = true; alone |= *exclusive; }
        // A reference ends with its last use, and with it what is reached
        // through it. (Unless it is itself borrowed.)
        if !lent && look.by_reference && !self.in_use(place.local, point, false) { return State::NOTHING; }
        // A value stored for a variable whose `let` isn't done yet.
        let here = match at { SegmentPoint::Edge { from, .. } => from, SegmentPoint::Before(l) | SegmentPoint::After(l) => l };
        let begun = |there: &BTreeSet<Location>| there.contains(&here) && !(matches!(at, SegmentPoint::Before(_)) && self.reads.contains(&(place.local, here)));
        if self.exists.get(&place.local).is_some_and(|there| !begun(there)) { return State::of("soon"); }
        // It holds its value, but what that borrows is gone.
        if self.barred.get(&place.local).is_some_and(|b| self.starts(at).iter().any(|p| b.contains_key(p))) { return State::of("barred"); }
        if parts.iter().all(|p| gone(p) && p.0 & GONE == 0) { return State::of("counted"); }
        State::of(match (parts.iter().any(gone), parts.iter().any(|p| !gone(p)), lent, alone) {
            (false, _, false, _) => "own", (false, _, _, false) => "own+shared", (false, _, _, true) => "own+mut",
            (_, true, false, _) => "partly", (_, true, _, false) => "partly+shared", (_, true, _, true) => "partly+mut",
            (_, false, false, _) => "maybe", (_, false, _, false) => "maybe+shared", (_, false, _, true) => "maybe+mut",
        })
    }
}

/// Every move out of a place, with the points it reaches before the place gets
/// a value again. (A scope's end and a drop are none.)
fn moved<'tcx>(tcx: TyCtxt<'tcx>, body: &Body<'tcx>, moves: &MoveData<'tcx>, first: &IndexVec<BasicBlock, usize>) -> BTreeMap<Local, Vec<(Gone, DenseBitSet<usize>)>> {
    let mut again: BTreeMap<Local, BTreeMap<Location, Vec<PlaceId>>> = BTreeMap::new();
    for i in &moves.inits { if let InitLocation::Statement(l) = i.location { let p = PlaceId::new(tcx, moves.move_paths[i.path].place); again.entry(p.local).or_default().entry(l).or_default().push(p); } }
    let points = body.basic_blocks.iter().map(|d| d.statements.len() + 1).sum();
    let mut out: BTreeMap<Local, Vec<_>> = BTreeMap::new();
    for m in moves.moves.iter().filter(|m| match body[m.source.block].statements.get(m.source.statement_index) {
        Some(s) => !matches!(s.kind, StatementKind::StorageDead(_)),
        None => !matches!(body[m.source.block].terminator().kind, TerminatorKind::Drop { .. }),
    }) {
        let place = PlaceId::new(tcx, moves.move_paths[m.path].place);
        let given: BTreeSet<Location> = again.get(&place.local).into_iter().flatten().filter(|(_, all)| all.iter().any(|p| is_part(&place, p))).map(|(l, _)| *l).collect();
        // From behind the move on, in each block to where it gets a value. (A
        // block is entered at its beginning, but for the first.)
        let mut reach = DenseBitSet::new_empty(points);
        let mut work = vec![m.source];
        let mut start = true;
        while let Some(at) = work.pop() {
            let end = body.terminator_loc(at.block);
            let from = if std::mem::take(&mut start) { at.statement_index + 1 } else { at.statement_index };
            let mut stop = None;
            // (Nothing is left of the block where its end moves.)
            if from <= end.statement_index {
                stop = given.range(Location { statement_index: from, ..at }..=end).next().map(|l| l.statement_index);
                // (Been there: then all behind it too.)
                if reach.contains(first[at.block] + from) { continue; }
                reach.insert_range(first[at.block] + from..=first[at.block] + stop.unwrap_or(end.statement_index));
            }
            crate::work::work(crate::work::Work::Values, 1);
            if stop.is_none() { work.extend(View::CheckedNormal.successors(body, at.block).into_iter().map(|b| b.start_location())); }
        }
        out.entry(place.local).or_default().push((Gone { place, at: m.source }, reach));
    }
    out
}

/// A place, looked at on every edge.
pub(super) struct Look {
    place: PlaceId,
    is_ref: bool,
    /// It is a reference, or reached through one.
    by_reference: bool,
    /// The parts of its variable that rustc moves on their own.
    moved: Vec<MovePathIndex>,
    /// What was left of them on the edge asked last, and what that means.
    #[allow(clippy::type_complexity)]
    last: RefCell<Option<(Vec<u8>, Rc<Vec<(u8, u8)>>)>>,
}

/// The points from which one of these uses may come, before a new value.
fn leading_to(before: &BTreeMap<BasicBlock, Vec<Location>>, uses: Vec<Location>, renewed: &BTreeSet<Location>) -> BTreeSet<Location> {
    let (mut points, mut work) = (BTreeSet::new(), uses);
    while let Some(l) = work.pop() {
        if !points.insert(l) { continue; }
        let prior: Vec<Location> = match l.statement_index.checked_sub(1) {
            Some(i) => vec![Location { statement_index: i, ..l }],
            None => before.get(&l.block).cloned().unwrap_or_default(),
        };
        work.extend(prior.into_iter().filter(|p| !renewed.contains(p)));
    }
    points
}

/// The loans the borrow checker has on each edge: its number, the place that is lent,
/// and whether nothing else may use it. A `&mut` for a call only keeps its place
/// from being changed until the call begins; while the call runs, whatever
/// it runs on the way (a closure's body), the place is the call's.
fn loans<'tcx>(tcx: TyCtxt<'tcx>, bwf: &BodyWithBorrowckFacts<'tcx>, points: &[Point]) -> Vec<Rc<Vec<(usize, PlaceId, bool)>>> {
    let body = &bwf.body;
    // A two-phase loan is a shared one from where it is made until the call
    // it is made for.
    let waiting: Vec<BTreeSet<Location>> = bwf.borrow_set.location_map().values().map(|loan| match loan.activation_location() {
        TwoPhaseActivation::ActivatedAt(done) => until(body, loan.reserve_location(), done),
        _ => BTreeSet::new(),
    }).collect();
    let mut on = Borrows::new(tcx, body, &bwf.region_inference_context, &bwf.borrow_set).iterate_to_fixpoint(tcx, body, None).into_results_cursor(body);
    let mut last: Option<(Vec<(usize, bool)>, Rc<Vec<(usize, PlaceId, bool)>>)> = None;
    points.iter().map(|point| {
        let (from, to) = match (point.during, point.at) {
            (Some(call), _) => (None, call),
            (_, SegmentPoint::Edge { from, to }) => (Some(from), to),
            (_, SegmentPoint::Before(l) | SegmentPoint::After(l)) => (None, l),
        };
        on.seek_before_primary_effect(to);
        let mut active: BTreeSet<usize> = on.get().iter().map(|l| l.index()).collect();
        if let Some(from) = from {
            on.seek_after_primary_effect(from);
            let out: BTreeSet<usize> = on.get().iter().map(|l| l.index()).collect();
            active.retain(|l| out.contains(l));
        }
        // (What has begun: everything up to the edge's start, or the call.)
        let begun = point.during.or(from);
        let now: Vec<(usize, bool)> = active.into_iter().filter_map(|l| {
            let loan = &bwf.borrow_set.location_map()[l];
            let exclusive = match loan.kind() { BorrowKind::Fake(_) => return None, BorrowKind::Shared => false, BorrowKind::Mut { .. } => true };
            let begun = match loan.activation_location() {
                TwoPhaseActivation::NotTwoPhase => true,
                TwoPhaseActivation::NotActivated => false,
                // (Where paths meet: unless the call it is made for is still to come.)
                TwoPhaseActivation::ActivatedAt(done) => begun.map_or(!waiting[l].contains(&to) && to != done, |f| !waiting[l].contains(&f)),
            };
            Some((l, exclusive && begun))
        }).collect();
        if let Some((_, all)) = last.as_ref().filter(|(l, _)| *l == now) { return all.clone(); }
        let all = Rc::new(now.iter().map(|&(l, alone)| (l, PlaceId::new(tcx, bwf.borrow_set.location_map()[l].borrowed_place()), alone)).collect());
        last = Some((now, Rc::clone(&all)));
        all
    }).collect()
}

/// Where each `let` variable exists: from rustc's read of the finished
/// binding on, until its storage ends.
pub(super) fn existence(body: &Body<'_>) -> BTreeMap<Local, BTreeSet<Location>> {
    let mut out: BTreeMap<Local, BTreeSet<Location>> = BTreeMap::new();
    for (block, data) in body.basic_blocks.iter_enumerated() {
        for (statement_index, st) in data.statements.iter().enumerate() {
            let StatementKind::FakeRead(read) = &st.kind else { continue };
            let (FakeReadCause::ForLet(_), Some(local)) = (&read.0, read.1.as_local()) else { continue };
            let there = out.entry(local).or_default();
            let mut work = vec![Location { block, statement_index }];
            while let Some(at) = work.pop() {
                if !there.insert(at) { continue; }
                match body[at.block].statements.get(at.statement_index) {
                    Some(s) if matches!(s.kind, StatementKind::StorageDead(l) if l == local) => {}
                    Some(_) => work.push(at.successor_within_block()),
                    None => work.extend(View::CheckedNormal.successors(body, at.block).into_iter().map(|b| b.start_location())),
                }
            }
        }
    }
    out
}

/// The points from one on, up to another.
pub(super) fn until(body: &Body<'_>, from: Location, done: Location) -> BTreeSet<Location> {
    let (mut after, mut work) = (BTreeSet::new(), vec![from]);
    while let Some(l) = work.pop() {
        if l == done || !after.insert(l) { continue; }
        if l.statement_index < body[l.block].statements.len() { work.push(l.successor_within_block()); }
        else { work.extend(View::RuntimeNormal.successors(body, l.block).into_iter().map(|b| b.start_location())); }
    }
    after
}
