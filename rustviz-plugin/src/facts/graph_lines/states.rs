//! What a place holds on each edge, straight from rustc: what is initialized
//! (its two dataflows), whether a use may still come, what is lent (the borrow
//! set), whether a use would be refused (`barred`). Nothing here knows today's
//! drawing or its tables.
use super::barred::Barred;
use crate::facts::graph::View;
use crate::facts::type_parts::field_ty;
use crate::facts::schema::{EndProjection, PlaceId, SegmentPoint};
use rustc_abi::{FieldIdx, VariantIdx, FIRST_VARIANT};
use rustc_borrowck::consumers::{BodyWithBorrowckFacts, Borrows, TwoPhaseActivation};
use rustc_middle::mir::visit::{MutatingUseContext, NonMutatingUseContext, PlaceContext, Visitor};
use rustc_middle::mir::{BasicBlock, Body, BorrowKind, CallReturnPlaces, FakeReadCause, Local, Location, Place, ProjectionElem, RETURN_PLACE, Statement, StatementKind, Terminator, TerminatorEdges, TerminatorKind};
use rustc_middle::ty::{Ty, TyCtxt, TyKind};
use rustc_mir_dataflow::impls::{MaybeInitializedPlaces, MaybeUninitializedPlaces};
use rustc_mir_dataflow::move_paths::{HasMoveData, MoveData, MovePathIndex};
use rustc_mir_dataflow::{Analysis, ResultsCursor};
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};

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

pub(super) fn is_part(part: &PlaceId, whole: &PlaceId) -> bool { part.local == whole.local && part.projection.starts_with(&whole.projection) }

/// The type of a place.
pub(super) fn type_of<'tcx>(tcx: TyCtxt<'tcx>, body: &Body<'tcx>, place: &PlaceId) -> Option<Ty<'tcx>> { walk(tcx, body, place, &mut |_, _| {}) }

fn walk<'tcx>(tcx: TyCtxt<'tcx>, body: &Body<'tcx>, place: &PlaceId, at: &mut dyn FnMut(usize, Ty<'tcx>)) -> Option<Ty<'tcx>> {
    let mut ty = body.local_decls.get(place.local)?.ty;
    let mut variant = FIRST_VARIANT;
    for (i, step) in place.projection.iter().enumerate() {
        at(i, ty);
        match step {
            EndProjection::Deref => ty = ty.builtin_deref(true)?,
            EndProjection::Field(f) => ty = field(tcx, body, ty, variant, *f)?,
            EndProjection::Downcast(v) => { variant = VariantIdx::from_usize(*v); continue; }
            _ => ty = ty.builtin_index()?,
        }
        variant = FIRST_VARIANT;
    }
    Some(ty)
}

fn field<'tcx>(tcx: TyCtxt<'tcx>, body: &Body<'tcx>, ty: Ty<'tcx>, variant: VariantIdx, i: usize) -> Option<Ty<'tcx>> {
    match ty.kind() {
        TyKind::Adt(adt, args) => Some(field_ty(tcx, body, adt.variants().get(variant)?.fields.get(FieldIdx::from_usize(i))?, args)),
        TyKind::Tuple(parts) => parts.get(i).copied(),
        TyKind::Closure(_, args) => args.as_closure().upvar_tys().get(i).copied(),
        _ => None,
    }
}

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

pub(super) struct Access { pub place: PlaceId, pub at: Location, pub act: Act }

struct Accesses<'a, 'tcx> { tcx: TyCtxt<'tcx>, body: &'a Body<'tcx>, found: Vec<Access> }

impl<'tcx> Visitor<'tcx> for Accesses<'_, 'tcx> {
    fn visit_statement(&mut self, s: &Statement<'tcx>, at: Location) {
        // (rustc's own notes do nothing to a place.)
        if matches!(s.kind, StatementKind::Assign(_) | StatementKind::Intrinsic(_)) { self.super_statement(s, at); }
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
        if let Some(act) = act { self.found.push(Access { place: PlaceId::new(self.tcx, *place), at, act }); }
        for step in place.projection {
            if let ProjectionElem::Index(l) = step { self.found.push(Access { place: PlaceId { local: l, projection: Vec::new() }, at, act: Act::Copy }); }
        }
    }
}

/// Every place the body's code touches, exactly.
pub(super) fn accesses<'tcx>(tcx: TyCtxt<'tcx>, body: &Body<'tcx>) -> Vec<Access> {
    let mut out = Accesses { tcx, body, found: Vec::new() };
    for (b, data) in body.basic_blocks.iter_enumerated().filter(|(_, d)| !d.is_cleanup) { out.visit_basic_block_data(b, data); }
    out.found
}

// ---------------------------------------------------------------- states

/// A value made for a part of a struct or tuple that is put together later:
/// the part, the point that makes it, and the points from there on. (What
/// is written as a constant has no point in MIR: its node stands for it.)
pub(super) struct Made { pub place: PlaceId, pub at: Option<Location>, pub node: Option<usize>, pub after: BTreeSet<Location> }

/// rustc's "maybe initialized", without what a `match` tells it: there, the
/// variants a value isn't count as gone. But nothing was taken from it.
struct Held<'a, 'tcx>(MaybeInitializedPlaces<'a, 'tcx>);

impl<'tcx> HasMoveData<'tcx> for Held<'_, 'tcx> {
    fn move_data(&self) -> &MoveData<'tcx> { self.0.move_data() }
}

impl<'tcx> Analysis<'tcx> for Held<'_, 'tcx> {
    type Domain = <MaybeInitializedPlaces<'tcx, 'tcx> as Analysis<'tcx>>::Domain;
    const NAME: &'static str = "held";
    fn bottom_value(&self, body: &Body<'tcx>) -> Self::Domain { self.0.bottom_value(body) }
    fn initialize_start_block(&self, body: &Body<'tcx>, state: &mut Self::Domain) { self.0.initialize_start_block(body, state); }
    fn apply_primary_statement_effect(&self, state: &mut Self::Domain, s: &Statement<'tcx>, at: Location) { self.0.apply_primary_statement_effect(state, s, at); }
    fn apply_primary_terminator_effect<'mir>(&self, state: &mut Self::Domain, t: &'mir Terminator<'tcx>, at: Location) -> TerminatorEdges<'mir, 'tcx> {
        self.0.apply_primary_terminator_effect(state, t, at)
    }
    fn apply_call_return_effect(&self, state: &mut Self::Domain, block: BasicBlock, places: CallReturnPlaces<'_, 'tcx>) { self.0.apply_call_return_effect(state, block, places); }
}

/// Whether a place may, and may not, hold its value.
type Bits = (bool, bool);

pub(super) struct States<'a, 'tcx> {
    tcx: TyCtxt<'tcx>,
    body: &'a Body<'tcx>,
    accesses: &'a [Access],
    paths: BTreeMap<PlaceId, MovePathIndex>,
    init: RefCell<ResultsCursor<'a, 'tcx, Held<'a, 'tcx>>>,
    uninit: RefCell<ResultsCursor<'a, 'tcx, MaybeUninitializedPlaces<'a, 'tcx>>>,
    exists: BTreeMap<Local, BTreeSet<Location>>,
    reads: BTreeSet<(Local, Location)>,
    loans: Vec<Vec<(PlaceId, bool)>>,
    pub made: Vec<Made>,
    barred: Barred,
    /// The ends of the blocks before each block.
    before: BTreeMap<BasicBlock, Vec<Location>>,
    /// Where a drop may look at what a variable borrows.
    drops: Vec<(Local, Location)>,
    /// Per variable, the points a use of its present value may still follow.
    used: RefCell<BTreeMap<Local, BTreeSet<Location>>>,
}

impl<'a, 'tcx> States<'a, 'tcx> {
    pub(super) fn new(tcx: TyCtxt<'tcx>, bwf: &'a BodyWithBorrowckFacts<'tcx>, moves: &'a MoveData<'tcx>, accesses: &'a [Access], points: &[Point], made: Vec<Made>, barred: Barred) -> Self {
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
        States {
            tcx, body, accesses, before, made, barred, drops,
            paths: moves.move_paths.iter_enumerated().map(|(i, p)| (PlaceId::new(tcx, p.place), i)).collect(),
            init: RefCell::new(Held(MaybeInitializedPlaces::new(tcx, body, moves)).iterate_to_fixpoint(tcx, body, None).into_results_cursor(body)),
            uninit: RefCell::new(MaybeUninitializedPlaces::new(tcx, body, moves).iterate_to_fixpoint(tcx, body, None).into_results_cursor(body)),
            exists: existence(body),
            reads: body.basic_blocks.iter_enumerated().flat_map(|(block, data)| data.statements.iter().enumerate()
                .filter_map(move |(statement_index, s)| match &s.kind {
                    StatementKind::FakeRead(r) if matches!(r.0, FakeReadCause::ForLet(_)) => Some((r.1.as_local()?, Location { block, statement_index })),
                    _ => None,
                })).collect(),
            loans: loans(tcx, bwf, points),
            used: RefCell::default(),
        }
    }

    /// Which of rustc's places may hold a value on an edge, and which may not.
    fn bits(&self, point: Point) -> impl Fn(MovePathIndex) -> Bits + '_ {
        let (mut init, mut uninit) = (self.init.borrow_mut(), self.uninit.borrow_mut());
        let mut stored = None;
        match (point.during, point.at) {
            (Some(call), _) => { init.seek_before_primary_effect(call); uninit.seek_before_primary_effect(call); }
            (_, SegmentPoint::Before(l) | SegmentPoint::After(l)) => { init.seek_before_primary_effect(l); uninit.seek_before_primary_effect(l); }
            (_, SegmentPoint::Edge { from, .. }) => {
                init.seek_after_primary_effect(from);
                uninit.seek_after_primary_effect(from);
                // (A call's result arrives on its way back.)
                if from.statement_index == self.body[from.block].statements.len() {
                    if let TerminatorKind::Call { destination, .. } = &self.body[from.block].terminator().kind { stored = Some(PlaceId::new(self.tcx, *destination)); }
                }
            }
        }
        let (has, lacks) = (init.get().clone(), uninit.get().clone());
        let arrived: BTreeSet<MovePathIndex> = stored.iter().flat_map(|s| self.paths.iter().filter(|(p, _)| is_part(p, s)).map(|(_, &i)| i)).collect();
        move |i| if arrived.contains(&i) { (true, false) } else { (has.contains(i), lacks.contains(i)) }
    }

    /// The smallest parts of a place that rustc moves apart, each with
    /// whether it is there. One, if nothing was ever taken out of it.
    fn parts(&self, place: &PlaceId, ty: Option<Ty<'tcx>>, bits: &dyn Fn(MovePathIndex) -> Bits, out: &mut Vec<Bits>) {
        let whole = (0..=place.projection.len()).rev().find_map(|n| self.paths.get(&PlaceId { local: place.local, projection: place.projection[..n].to_vec() }));
        let own = whole.map_or((true, false), |&i| bits(i));
        let steps: BTreeSet<&EndProjection> = self.paths.keys().filter(|p| is_part(p, place) && **p != *place).map(|p| &p.projection[place.projection.len()]).collect();
        let Some(ty) = ty.filter(|t| !steps.is_empty() && !t.is_ref() && !t.is_raw_ptr()) else { out.push(own); return };
        let with = |step: EndProjection| { let mut p = place.clone(); p.projection.push(step); p };
        let n = out.len();
        match ty.kind() {
            TyKind::Adt(adt, _) if adt.is_enum() => for step in steps {
                let EndProjection::Downcast(v) = step else { continue };
                let inside = with(step.clone());
                for f in 0..adt.variant(VariantIdx::from_usize(*v)).fields.len() {
                    let mut p = inside.clone();
                    p.projection.push(EndProjection::Field(f));
                    self.parts(&p, field(self.tcx, self.body, ty, VariantIdx::from_usize(*v), f), bits, out);
                }
            },
            _ if ty.is_box() => self.parts(&with(EndProjection::Deref), ty.boxed_ty(), bits, out),
            TyKind::Adt(adt, _) if adt.is_struct() => for f in 0..adt.non_enum_variant().fields.len() { self.parts(&with(EndProjection::Field(f)), field(self.tcx, self.body, ty, FIRST_VARIANT, f), bits, out); },
            TyKind::Tuple(fields) => for (f, t) in fields.iter().enumerate() { self.parts(&with(EndProjection::Field(f)), Some(t), bits, out); },
            TyKind::Closure(_, args) => for (f, t) in args.as_closure().upvar_tys().iter().enumerate() { self.parts(&with(EndProjection::Field(f)), Some(t), bits, out); },
            _ => {
                // (Elements: those taken out by name, and the rest.)
                let taken = steps.len();
                for step in steps { self.parts(&with(step.clone()), ty.builtin_index(), bits, out); }
                let all = matches!(ty.kind(), TyKind::Array(_, len) if len.try_to_target_usize(self.tcx).is_some_and(|len| len == taken as u64));
                if !all { out.push(own); }
            }
        }
        if out.len() == n { out.push(own); }
    }

    /// Whether a variable is still used before it gets a new value: it, a part
    /// of it, or what it points to. (The Book: a reference lasts through the
    /// last time it is used. rustc asks it of the variable as a whole, so all
    /// references in one variable last as long. What was reborrowed through a
    /// `&mut` is a loan of its own.)
    fn in_use(&self, local: Local, point: Point) -> bool {
        let at = point.during.unwrap_or(match point.at { SegmentPoint::Edge { to, .. } => to, SegmentPoint::Before(l) | SegmentPoint::After(l) => l });
        self.used.borrow_mut().entry(local).or_insert_with(|| {
            let whole = |a: &Access| a.act == Act::Store && a.place.projection.is_empty();
            let of = || self.accesses.iter().filter(|a| a.place.local == local);
            let mut uses: Vec<Location> = of().filter(|a| !whole(a)).map(|a| a.at).chain(self.drops.iter().filter(|d| d.0 == local).map(|d| d.1)).collect();
            // (What a function returns is used by its caller.)
            if local == RETURN_PLACE {
                uses.extend(self.body.basic_blocks.iter_enumerated().filter(|(_, d)| matches!(d.terminator().kind, TerminatorKind::Return)).map(|(b, _)| self.body.terminator_loc(b)));
            }
            leading_to(&self.before, uses, &of().filter(|a| whole(a)).map(|a| a.at).collect())
        }).contains(&at)
    }

    /// What a place shows on an edge. `-`: nothing.
    pub(super) fn of(&self, place: &PlaceId, edge: usize, point: Point) -> String {
        let at = point.at;
        let mut parts = Vec::new();
        self.parts(place, type_of(self.tcx, self.body, place), &self.bits(point), &mut parts);
        let has = |b: &Bits| b.0;
        let lacks = |b: &Bits| b.1;
        if !parts.iter().any(has) {
            // Its value is made already, but the whole it goes into isn't yet.
            let coming = self.made.iter().any(|m| is_part(place, &m.place) && (m.node == Some(point.from) || match at {
                SegmentPoint::Edge { from, .. } => m.after.contains(&from),
                SegmentPoint::Before(l) | SegmentPoint::After(l) => m.after.contains(&l) && Some(l) != m.at,
            }));
            return if coming { "soon" } else { "-" }.to_owned();
        }
        let loans: Vec<bool> = self.loans.get(edge).into_iter().flatten().filter(|(lent, _)| is_part(lent, place) || is_part(place, lent)).map(|l| l.1).collect();
        // A reference ends with its last use, and with it what is reached
        // through it. (Unless it is itself borrowed.)
        let mut references = through(self.tcx, self.body, place);
        if type_of(self.tcx, self.body, place).is_some_and(|t| t.is_ref()) { references.push(place.clone()); }
        if loans.is_empty() && !references.is_empty() && !self.in_use(place.local, point) { return "-".to_owned(); }
        // A value stored for a variable whose `let` isn't done yet.
        let here = match at { SegmentPoint::Edge { from, .. } => from, SegmentPoint::Before(l) | SegmentPoint::After(l) => l };
        let begun = |there: &BTreeSet<Location>| there.contains(&here) && !(matches!(at, SegmentPoint::Before(_)) && self.reads.contains(&(place.local, here)));
        if self.exists.get(&place.local).is_some_and(|there| !begun(there)) { return "soon".to_owned(); }
        // It holds its value, but what that borrows is gone.
        let barred = self.barred.get(&place.local).is_some_and(|after| match at {
            SegmentPoint::Edge { from, .. } => after.contains(&from),
            SegmentPoint::Before(l) | SegmentPoint::After(l) => self.before.get(&l.block).into_iter().flatten().any(|p| after.contains(p)),
        });
        if barred { return "barred".to_owned(); }
        let mut s = if !parts.iter().any(lacks) { "own" } else if parts.iter().any(|p| !lacks(p)) { "partly" } else { "maybe" }.to_owned();
        // (What restricts a part restricts the whole.)
        if loans.contains(&true) { s.push_str("+mut"); } else if !loans.is_empty() { s.push_str("+shared"); }
        s
    }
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

/// The loans the borrow checker has on each edge: the place that is lent, and
/// whether nothing else may use it. A `&mut` for a call only keeps its place
/// from being changed until the call begins; while the call runs, whatever
/// it runs on the way (a closure's body), the place is the call's.
fn loans<'tcx>(tcx: TyCtxt<'tcx>, bwf: &BodyWithBorrowckFacts<'tcx>, points: &[Point]) -> Vec<Vec<(PlaceId, bool)>> {
    let body = &bwf.body;
    // A two-phase loan is a shared one from where it is made until the call
    // it is made for.
    let waiting: Vec<BTreeSet<Location>> = bwf.borrow_set.location_map().values().map(|loan| match loan.activation_location() {
        TwoPhaseActivation::ActivatedAt(done) => until(body, loan.reserve_location(), done),
        _ => BTreeSet::new(),
    }).collect();
    let mut on = Borrows::new(tcx, body, &bwf.region_inference_context, &bwf.borrow_set).iterate_to_fixpoint(tcx, body, None).into_results_cursor(body);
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
        active.into_iter().filter_map(|l| {
            let loan = &bwf.borrow_set.location_map()[l];
            let exclusive = match loan.kind() { BorrowKind::Fake(_) => return None, BorrowKind::Shared => false, BorrowKind::Mut { .. } => true };
            let begun = match loan.activation_location() {
                TwoPhaseActivation::NotTwoPhase => true,
                TwoPhaseActivation::NotActivated => false,
                TwoPhaseActivation::ActivatedAt(_) => begun.is_some_and(|f| !waiting[l].contains(&f)),
            };
            Some((PlaceId::new(tcx, loan.borrowed_place()), exclusive && begun))
        }).collect()
    }).collect()
}

/// Where each `let` variable exists: from rustc's read of the finished
/// binding on, until its storage ends.
fn existence(body: &Body<'_>) -> BTreeMap<Local, BTreeSet<Location>> {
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
