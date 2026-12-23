//! M0: one value-flow service per body (qual1 finding 16). It answers
//! where the value in a MIR place came from at a MIR location, and which
//! place a reference created there points to, from reaching definitions
//! over the body's runtime CFG. No source text, name or row takes part.
//!
//! Reaching definitions are a forward fixed point over the blocks that
//! run (no borrowck-only edge, no cleanup). A definition stores into a
//! place without a dereference: an assignment, a call's return (on its
//! return edge only), an incoming argument. A later store into part of a
//! defined place leaves a hole in the older definition, so a read of that
//! part sees only the newer one, on exactly the paths it runs on. A
//! mutable borrow or raw address of a place (or a shared borrow of a type
//! with interior mutability) clobbers it: what is read there afterwards is
//! unknown until a new definition, because a write through the reference
//! can happen at any later point. There is no hop limit: a chain of
//! copies, aggregates and borrows is followed to its end, and a cycle is
//! reported as unknown.
//!
//! The result keeps the cases apart: one definite source, complete
//! alternatives (each with the reaching definitions that select it), and
//! unknown or incomplete sources with the reason. A call result keeps its
//! call occurrence and the exact typed projection read out of it, so a
//! subslice or a payload is never the whole returned value. A new value
//! (an aggregate, an operator, a cast) is a new value, not its inputs.

use rustc_middle::mir::{
    BasicBlock, Body, BorrowKind, CastKind, Local, Location, Operand, Place, PlaceElem, ProjectionElem, Rvalue,
    StatementKind, TerminatorKind,
};
use rustc_middle::ty::{TyCtxt, TypeVisitableExt};
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};

/// How a definition writes its place.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum DefKind {
    /// `place = rvalue` at this statement.
    Assign,
    /// A call returns into the place, on the call's return edge.
    CallReturn,
    /// The value a parameter has on entry.
    Argument,
    /// A mutable borrow, raw address or interior-mutable shared borrow:
    /// the place may change through it at any later point.
    Clobber,
    /// `SetDiscriminant` or inline assembly output: an unknown store.
    Opaque,
    /// fubatch1 item 1: a store through a mutable reference that
    /// definitely points to the place (`slot_writes`): `*p = value` (its
    /// statement's right-hand side), or on a call's return edge
    /// `mem::swap`'s other slot's old value or `mem::replace`'s argument
    /// (`Def::from`).
    Through,
}

#[derive(Clone, Debug)]
struct Def<'tcx> {
    place: Place<'tcx>,
    at: Location,
    kind: DefKind,
    /// A `Through` store's source.
    from: super::slot_writes::WriteFrom<'tcx>,
}

/// A reaching definition and the later stores into parts of its place
/// (by definition index) on the path it reaches by.
type Reach = (usize, Vec<usize>);

/// Why a source isn't known.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, serde::Serialize)]
pub(crate) enum Unknown {
    /// Nothing defines the place on any path reaching the read.
    NoDefinition,
    /// The place may have changed through a reference taken at this location.
    Clobbered(#[serde(serialize_with = "location")] Location),
    /// Part of the read place was stored separately (a composite value).
    Partial(#[serde(serialize_with = "location")] Location),
    /// A store the service doesn't model (inline assembly, a discriminant write).
    Opaque(#[serde(serialize_with = "location")] Location),
    /// The definitions form a cycle with no source outside it.
    Cycle,
    /// A projection the definition can't select (another enum variant, an
    /// index into a new array, a part of a constant).
    Projection(#[serde(serialize_with = "location")] Location),
    /// This alternative constructs another enum variant, without this slot.
    Absent(#[serde(serialize_with = "location")] Location),
    /// A raw pointer's referent.
    RawPointer(#[serde(serialize_with = "location")] Location),
}

fn location<S: serde::Serializer>(at: &Location, s: S) -> Result<S::Ok, S::Error> {
    s.serialize_str(&format!("{at:?}"))
}

/// The source of a value or the place a reference denotes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Origin<'tcx> {
    /// The value at this place: a stop place (a displayed binding, a
    /// parameter's incoming value, a static), with its full projection. A
    /// dereference of a stop reference stays a dereference (`*r`).
    Place(Place<'tcx>),
    /// The part `projection` of the value the call at `call` returned. A
    /// leading `Deref` reads through a returned reference.
    CallResult { call: Location, projection: Vec<PlaceElem<'tcx>> },
    /// A new reference made by the borrow at `at`, to `referent` (a
    /// `Place`, a `CallResult` place or a `Temporary`).
    Borrow { at: Location, mutable: bool, referent: Box<Origin<'tcx>> },
    /// An anonymous compiler temporary (or part of it) as a place: what a
    /// borrow of `&String::new()` points to.
    Temporary(Place<'tcx>),
    Constant { at: Location },
    /// A new value made at `at` (an aggregate, an operator result, a
    /// cast): it is not any of its inputs.
    New { at: Location, what: &'static str },
}

impl Origin<'_> {
    /// The call occurrence this value or place comes out of, if any.
    pub(crate) fn call(&self) -> Option<Location> {
        match self {
            Origin::CallResult { call, .. } => Some(*call),
            Origin::Borrow { referent, .. } => referent.call(),
            _ => None,
        }
    }
}

/// Where a call's whole result is inside another value (`contains_result`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Containment {
    pub path: Vec<usize>,
}

/// One source alternative, with how it was reached.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Traced<'tcx> {
    pub origin: Origin<'tcx>,
    /// Reaching definitions that select this alternative, from the read
    /// outward: the path condition, as MIR stores.
    pub via: Vec<Location>,
    /// Some step copied the value (rather than moving it).
    pub copied: bool,
    /// Borrows dereferenced on the way (a reborrow reads through them).
    pub through: Vec<Location>,
    /// A pointer coercion (`&[T; N]` to `&[T]`) on the way: the referent is
    /// the same place, the reference value is new.
    pub coerced: bool,
}

/// The provenance result (M0 item 4): complete alternatives, and the
/// reasons some sources aren't known. One alternative and no unknown is a
/// definite source.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Provenance<'tcx> {
    pub alternatives: Vec<Traced<'tcx>>,
    pub unknown: Vec<Unknown>,
}

/// The provenance result's class, as the census counts it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, serde::Serialize)]
pub(crate) enum Class { Definite, Alternatives, Incomplete, Unknown }

/// A reference's target, distinct from the region constraints on its value.
/// `within` is an exact library view relationship (an element or subslice),
/// not permission to call the enclosing collection the exact referent.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Referent<'tcx> {
    pub place: Place<'tcx>,
    pub within: bool,
    /// The immediate address used to create a reborrow, when different from
    /// the resolved target. This is a historical path, not the pointer's slot.
    pub reborrow: Option<Place<'tcx>>,
}

#[derive(Clone, Debug, Default)]
pub(crate) struct ReferenceTargets<'tcx> {
    pub targets: Vec<Referent<'tcx>>,
    pub unknown: BTreeSet<&'static str>,
    pub absent: bool,
    pub iterator: bool,
    /// The constants (`x = const "b"`, a promoted `&Ok(2)`, a const's
    /// value) a reference value is, or reborrows: their stores. Each is
    /// also an unknown ("constant reference"): no place is its referent.
    pub constants: Vec<Location>,
}

impl<'tcx> ReferenceTargets<'tcx> {
    fn unknown(reason: &'static str) -> Self {
        Self { targets: Vec::new(), unknown: BTreeSet::from([reason]), absent: false, iterator: false, constants: Vec::new() }
    }

    fn one(place: Place<'tcx>) -> Self {
        Self { targets: vec![Referent { place, within: false, reborrow: None }], unknown: BTreeSet::new(), absent: false, iterator: false, constants: Vec::new() }
    }

    fn constant(at: Location) -> Self {
        Self { constants: vec![at], ..Self::unknown("constant reference") }
    }

    pub(super) fn add(&mut self, other: Self) {
        for target in other.targets {
            if !self.targets.contains(&target) { self.targets.push(target); }
        }
        for at in other.constants {
            if !self.constants.contains(&at) { self.constants.push(at); }
        }
        self.unknown.extend(other.unknown);
        self.absent |= other.absent;
        self.iterator |= other.iterator;
    }

    pub(crate) fn class(&self) -> Class {
        match (self.targets.len(), self.unknown.is_empty()) {
            (0, _) => Class::Unknown,
            (_, false) => Class::Incomplete,
            (1, true) => Class::Definite,
            _ => Class::Alternatives,
        }
    }
}


impl<'tcx> Provenance<'tcx> {
    fn unknown(why: Unknown) -> Self {
        Self { alternatives: Vec::new(), unknown: vec![why] }
    }

    fn one(traced: Traced<'tcx>) -> Self {
        Self { alternatives: vec![traced], unknown: Vec::new() }
    }

    pub(crate) fn class(&self) -> Class {
        match (self.alternatives.len(), self.unknown.is_empty()) {
            (0, _) => Class::Unknown,
            (_, false) => Class::Incomplete,
            (1, true) => Class::Definite,
            _ => Class::Alternatives,
        }
    }

    /// The source, when it is the only one on every path.
    pub(crate) fn definite(&self) -> Option<&Traced<'tcx>> {
        match self.alternatives.as_slice() {
            [one] if self.unknown.is_empty() => Some(one),
            _ => None,
        }
    }

    /// Every alternative, when the set is complete.
    pub(crate) fn complete(&self) -> Option<&[Traced<'tcx>]> {
        (self.unknown.is_empty() && !self.alternatives.is_empty()).then_some(self.alternatives.as_slice())
    }

    pub(super) fn add(&mut self, other: Self) {
        for traced in other.alternatives {
            // The same source on two paths is one source.
            if let Some(same) = self.alternatives.iter_mut().find(|t| t.origin == traced.origin) {
                same.copied |= traced.copied;
                same.coerced |= traced.coerced;
                continue;
            }
            self.alternatives.push(traced);
        }
        for why in other.unknown {
            if !self.unknown.contains(&why) { self.unknown.push(why); }
        }
    }

    fn map(mut self, f: impl Fn(&mut Traced<'tcx>)) -> Self {
        self.alternatives.iter_mut().for_each(f);
        self
    }
}

/// Which calls `carries` follows from an argument to the result.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Calls {
    /// Deref and index protocol calls, whose result is derived from the
    /// receiver: the calls a loan is handed through, not consumed by.
    Protocols,
    /// Any call whose signature ties the result to an argument.
    Signatures,
}

/// Which locals a value query stops at: their places are the source.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Stop<'s> {
    /// Displayed bindings (the drawing's columns), parameters and statics:
    /// where a transfer comes from.
    At(&'s BTreeSet<Local>),
    /// Only parameters' incoming values: what a value actually contains,
    /// through user variables too.
    Contents,
}

impl Stop<'_> {
    /// The memo key of a stop set (by content: two queries with equal sets share results).
    fn key(self) -> u64 {
        use std::hash::{Hash, Hasher};
        match self {
            Stop::Contents => 0,
            Stop::At(locals) => {
                let mut hasher = std::hash::DefaultHasher::new();
                locals.hash(&mut hasher);
                hasher.finish() | 1
            }
        }
    }
}

/// A place as a memo key, without its types: hashing a type with
/// region variables panics in some compiler sessions.
type PlaceKey = (Local, Vec<ElemKey>);
type ElemKey = (u8, u64, u64);

fn elem_key(elem: PlaceElem<'_>) -> ElemKey {
    match elem {
        ProjectionElem::Deref => (0, 0, 0),
        ProjectionElem::Field(f, _) => (1, f.index() as u64, 0),
        ProjectionElem::Index(l) => (2, l.index() as u64, 0),
        ProjectionElem::ConstantIndex { offset, min_length, from_end } => (3 + u8::from(from_end), offset, min_length),
        ProjectionElem::Subslice { from, to, from_end } => (5 + u8::from(from_end), from, to),
        ProjectionElem::Downcast(_, v) => (7, v.index() as u64, 0),
        _ => (8, 0, 0),
    }
}

fn place_key(place: Place<'_>) -> PlaceKey {
    (place.local, place.projection.iter().map(elem_key).collect())
}

/// The queries in progress in one recursive walk over reference values
/// (`reference_targets`, `carries`, `may_carry`). Each step of such a walk
/// asks a fresh `Flow::value` query, so `value`'s own lap guard never sees
/// the chain; the walk keeps its own cycle criterion (#2023):
/// - a place query re-entered at the same location on the same root, with
///   the same projection or one extending it: the value one pass further
///   round a loop (`cur`, then `(*((cur as Some).0)).next`, ...);
/// - a call-result query re-entered on the same call with the same path
///   or one extending it: a call whose result, from an earlier pass of a
///   loop, feeds its own receiver (`while let Some(n) = cur.as_mut() {
///   cur = &mut n.next; }`).
///
/// A query cut there is unknown. `MAX_WALK_DEPTH` is a backstop only.
#[derive(Default)]
struct Walk {
    places: Vec<(Location, PlaceKey)>,
    calls: Vec<(Location, Vec<ElemKey>)>,
}

/// A backstop on a walk's nesting, past its cycle criterion.
const MAX_WALK_DEPTH: usize = 256;

impl Walk {
    /// Enter a place query; `false`: it laps one in progress (cut it).
    fn enter(&mut self, at: Location, key: PlaceKey) -> bool {
        let laps = self.places.iter().any(|(a, k)| *a == at && k.0 == key.0 && key.1.starts_with(&k.1));
        if laps || self.places.len() + self.calls.len() >= MAX_WALK_DEPTH { return false; }
        self.places.push((at, key));
        true
    }

    fn leave(&mut self) { self.places.pop(); }

    /// Enter a call-result query; `false`: it laps one in progress.
    fn enter_call(&mut self, call: Location, path: &[PlaceElem<'_>]) -> bool {
        let path: Vec<ElemKey> = path.iter().copied().map(elem_key).collect();
        let laps = self.calls.iter().any(|(c, p)| *c == call && path.starts_with(p));
        if laps || self.places.len() + self.calls.len() >= MAX_WALK_DEPTH { return false; }
        self.calls.push((call, path));
        true
    }

    fn leave_call(&mut self) { self.calls.pop(); }

    /// This exact place query is in progress.
    fn in_progress(&self, at: Location, key: &PlaceKey) -> bool {
        self.places.iter().any(|(a, k)| *a == at && k == key)
    }
}

/// The queries an "on some path" walk (`carries`, `may_carry`) has
/// answered or is answering: each is asked once, and a lap of one in
/// progress is cut.
#[derive(Default)]
struct Seen {
    done: BTreeSet<(Location, PlaceKey)>,
    walk: Walk,
}

/// Place comparison by MIR identity: fields and variants by index, a
/// runtime index never equal to another (its value may differ).
fn same_elem<'tcx>(a: &PlaceElem<'tcx>, b: &PlaceElem<'tcx>) -> bool {
    match (a, b) {
        (ProjectionElem::Field(x, _), ProjectionElem::Field(y, _)) => x == y,
        (ProjectionElem::Downcast(_, x), ProjectionElem::Downcast(_, y)) => x == y,
        (ProjectionElem::Index(_), _) | (_, ProjectionElem::Index(_)) => false,
        (ProjectionElem::OpaqueCast(_), ProjectionElem::OpaqueCast(_)) => true,
        _ => a == b,
    }
}

/// `prefix` is `place` or encloses it.
fn encloses<'tcx>(prefix: &Place<'tcx>, place: &Place<'tcx>) -> bool {
    prefix.local == place.local && prefix.projection.len() <= place.projection.len()
        && prefix.projection.iter().zip(place.projection.iter()).all(|(a, b)| same_elem(&a, &b))
}

/// `prefix` is `place` or encloses it (by MIR identity).
pub(crate) fn encloses_place<'tcx>(prefix: &Place<'tcx>, place: &Place<'tcx>) -> bool {
    encloses(prefix, place)
}

/// No memory in common: different fields, or different constant indices.
/// `union_base(k)` says the place `a.projection[..k]` is a union's: its
/// fields share their storage, so two of them overlap (txfix28 C062:
/// `slots.right = [&b]` writes what `slots.left[0]` reads).
fn disjoint_unless<'tcx>(a: &Place<'tcx>, b: &Place<'tcx>, union_base: impl Fn(usize) -> bool) -> bool {
    if a.local != b.local { return true; }
    for (k, (x, y)) in a.projection.iter().zip(b.projection.iter()).enumerate() {
        match (x, y) {
            (ProjectionElem::Field(i, _), ProjectionElem::Field(j, _)) if i != j && union_base(k) => return false,
            (ProjectionElem::Field(i, _), ProjectionElem::Field(j, _)) if i != j => return true,
            (ProjectionElem::ConstantIndex { offset: i, from_end: false, .. },
                ProjectionElem::ConstantIndex { offset: j, from_end: false, .. }) if i != j => return true,
            _ if same_elem(&x, &y) => continue,
            _ => return false,
        }
    }
    false
}

/// The first dereference of a reference or raw pointer in `place`. What a
/// Box points to is part of the place that owns the Box: no indirection.
pub(super) fn reference_deref<'tcx>(tcx: TyCtxt<'tcx>, body: &Body<'tcx>, place: Place<'tcx>) -> Option<usize> {
    place.iter_projections().position(|(base, elem)| elem == ProjectionElem::Deref && !base.ty(body, tcx).ty.is_box())
}

/// The service for one body.
pub(crate) struct Flow<'a, 'tcx> {
    tcx: TyCtxt<'tcx>,
    body: &'a Body<'tcx>,
    defs: Vec<Def<'tcx>>,
    /// Definitions each statement makes, in order (the location's index).
    made: BTreeMap<Location, Vec<usize>>,
    /// The call-return definition each call makes on its return edge.
    returns: BTreeMap<BasicBlock, usize>,
    /// Fixed-point definitions at block entry, grouped by MIR local.
    entry: BTreeMap<BasicBlock, Vec<Reach>>,
    runs: BTreeSet<BasicBlock>,
    /// Memoized value queries (place, location, contents?) and those in progress.
    memo: RefCell<BTreeMap<(PlaceKey, Location, u64), Provenance<'tcx>>>,
    active: RefCell<BTreeSet<(PlaceKey, Location, u64)>>,
    // A dereference walk can re-enter even after value() returns a cached
    // answer. A loop carrying a subslice adds another projection each lap.
    resolving: RefCell<BTreeSet<(PlaceKey, Location, u64, bool)>>,
    /// The projection lengths of the value queries in progress, per
    /// (local, location, stop set). A query that re-enters one of them with
    /// a longer projection is following a value around a loop one lap
    /// further (`cur = (*cur).next` on a `Box`-linked list: `cur`, then
    /// `(*((cur as Some).0)).next`, ...), so the key alone never repeats.
    active_roots: RefCell<BTreeMap<(Local, Location, u64), Vec<usize>>>,
}

/// A backstop on nested value queries, past the lap guard in `Flow::value`.
const MAX_VALUE_DEPTH: usize = 256;

/// Normal control-flow successors. Keep every switch target.
pub(crate) fn runtime_successors<'tcx>(_tcx: TyCtxt<'tcx>, body: &Body<'tcx>, block: BasicBlock) -> Vec<BasicBlock> {
    super::graph::View::RuntimeNormal.successors(body, block)
}

impl<'a, 'tcx> Flow<'a, 'tcx> {
    /// Follow all normal edges.
    pub(crate) fn new(tcx: TyCtxt<'tcx>, body: &'a Body<'tcx>) -> Self {
        Self::over(tcx, body, None)
    }

    /// The service over exactly `blocks` and their real edges (the fact
    /// layer's view, which keeps both arms of a switch on a constant).
    pub(crate) fn over(tcx: TyCtxt<'tcx>, body: &'a Body<'tcx>, blocks: Option<&BTreeSet<BasicBlock>>) -> Self {
        // A borrow can change its place only where something writes through
        // it: on the conservative graph (every such borrow clobbers its
        // place from the borrow on), find those writes; then rebuild with
        // the place clobbered at each write instead.
        let conservative = Self::build(tcx, body, None, blocks);
        let sites = conservative.write_sites();
        let mut overlap = std::collections::HashMap::new();
        let writes: BTreeMap<Location, Vec<Place<'tcx>>> = conservative.defs.iter()
            .filter(|def| def.kind == DefKind::Clobber)
            .flat_map(|def| conservative.clobber_writes(def, &sites, &mut overlap).into_iter().map(move |at| (at, def.place)))
            .fold(BTreeMap::new(), |mut map, (at, place)| { map.entry(at).or_insert_with(Vec::new).push(place); map });
        Self::build(tcx, body, Some(&writes), blocks)
    }

    /// `writes`: where each borrowed place may change through its borrow
    /// (`None`: from the borrow on, conservatively).
    fn build(tcx: TyCtxt<'tcx>, body: &'a Body<'tcx>, writes: Option<&BTreeMap<Location, Vec<Place<'tcx>>>>,
        blocks: Option<&BTreeSet<BasicBlock>>) -> Self {
        let env = body.typing_env(tcx);
        let mut defs = Vec::new();
        let mut made: BTreeMap<Location, Vec<usize>> = BTreeMap::new();
        let mut returns = BTreeMap::new();
        let push = |defs: &mut Vec<Def<'tcx>>, place: Place<'tcx>, at, kind| {
            defs.push(Def { place, at, kind, from: super::slot_writes::WriteFrom::Rvalue }); defs.len() - 1
        };
        // (fubatch1 item 1: a write through a reference that definitely
        // points to one slot stores into that slot; it doesn't clobber it.)
        let slot_writes = super::slot_writes::slot_writes(tcx, body);
        let precise = |at: Location, clobbered: &Place<'tcx>| slot_writes.at(at).iter()
            .any(|w| w.reference && encloses(clobbered, &w.slot));
        // The blocks that run, by the same edges as the fixed point.
        let mut runs = BTreeSet::new();
        let successors = |block: BasicBlock| -> Vec<BasicBlock> {
            match blocks {
                Some(set) => super::rows::real_successor_blocks(body, block).into_iter().filter(|b| set.contains(b)).collect(),
                None => runtime_successors(tcx, body, block),
            }
        };
        let mut queue = vec![rustc_middle::mir::START_BLOCK];
        while let Some(block) = queue.pop() {
            if body.basic_blocks[block].is_cleanup || !runs.insert(block) { continue; }
            queue.extend(successors(block));
        }
        for &block in &runs {
            let data = &body.basic_blocks[block];
            for (statement_index, st) in data.statements.iter().enumerate() {
                let at = Location { block, statement_index };
                let mut here = Vec::new();
                match &st.kind {
                    StatementKind::Assign(a) => {
                        let clobbered = match &a.1 {
                            Rvalue::Ref(_, BorrowKind::Mut { .. }, p) | Rvalue::RawPtr(_, p) => Some(*p),
                            Rvalue::Ref(_, BorrowKind::Shared, p)
                                if !crate::facts::type_parts::is_freeze(tcx, env, tcx.erase_and_anonymize_regions(p.ty(body, tcx).ty)) => Some(*p),
                            _ => None,
                        };
                        let direct = |p: &Place<'tcx>| reference_deref(tcx, body, *p).is_none();
                        if let Some(p) = clobbered.filter(|p| direct(p) && writes.is_none()) {
                            here.push(push(&mut defs, p, at, DefKind::Clobber));
                        }
                        if direct(&a.0) { here.push(push(&mut defs, a.0, at, DefKind::Assign)); }
                    }
                    StatementKind::SetDiscriminant { place, .. } if reference_deref(tcx, body, **place).is_none() => {
                        here.push(push(&mut defs, **place, at, DefKind::Opaque));
                    }
                    _ => {}
                }
                for &p in writes.and_then(|w| w.get(&at)).into_iter().flatten().filter(|p| !precise(at, p)) {
                    here.push(push(&mut defs, p, at, DefKind::Clobber));
                }
                if writes.is_some() {
                    for w in slot_writes.at(at).iter().filter(|w| w.reference) {
                        here.push(push(&mut defs, w.slot, at, DefKind::Through));
                    }
                }
                if !here.is_empty() { made.insert(at, here); }
            }
            let at = body.terminator_loc(block);
            for &p in writes.and_then(|w| w.get(&at)).into_iter().flatten().filter(|p| !precise(at, p)) {
                let def = push(&mut defs, p, at, DefKind::Clobber);
                made.entry(at).or_default().push(def);
            }
            // (A swap's or a replace's slots are stored on the call's
            // return edge, the only one that runs: from the values before
            // the call.)
            if writes.is_some() {
                for w in slot_writes.at(at).iter().filter(|w| w.reference) {
                    defs.push(Def { place: w.slot, at, kind: DefKind::Through, from: w.from });
                    made.entry(at).or_default().push(defs.len() - 1);
                }
            }
            match &data.terminator().kind {
                TerminatorKind::Call { destination, target: Some(_), .. } if reference_deref(tcx, body, *destination).is_none() => {
                    returns.insert(block, push(&mut defs, *destination, at, DefKind::CallReturn));
                }
                TerminatorKind::InlineAsm { operands, .. } => {
                    use rustc_middle::mir::InlineAsmOperand;
                    let here: Vec<_> = operands.iter().filter_map(|op| match op {
                        InlineAsmOperand::Out { place: Some(p), .. } | InlineAsmOperand::InOut { out_place: Some(p), .. }
                            if reference_deref(tcx, body, *p).is_none() => Some(*p),
                        _ => None,
                    }).map(|p| push(&mut defs, p, at, DefKind::Opaque)).collect();
                    if !here.is_empty() { made.entry(at).or_default().extend(here); }
                }
                _ => {}
            }
        }
        let arguments: Vec<_> = body.args_iter().map(|local| push(&mut defs, Place::from(local), Location::START, DefKind::Argument)).collect();
        let mut flow = Self {
            tcx, body, defs, made, returns, entry: BTreeMap::new(), runs,
            memo: RefCell::new(BTreeMap::new()), active: RefCell::new(BTreeSet::new()),
            resolving: RefCell::default(),
            active_roots: RefCell::new(BTreeMap::new()),
        };
        // The fixed point, in reverse postorder.
        let order: Vec<BasicBlock> = body.basic_blocks.reverse_postorder().iter().copied()
            .filter(|b| flow.runs.contains(b)).collect();
        let start: BTreeSet<Reach> = arguments.iter().map(|&d| (d, Vec::new())).collect();
        let mut entries = BTreeMap::from([(rustc_middle::mir::START_BLOCK, start)]);
        let mut changed = true;
        while changed {
            changed = false;
            for &block in &order {
                let Some(state) = entries.get(&block).cloned() else { continue };
                crate::work::work(crate::work::Work::Values, body.basic_blocks[block].statements.len() + state.len());
                let out = flow.through_statements(block, state, usize::MAX, None);
                for next in successors(block) {
                    let mut out = out.clone();
                    if let (Some(&def), TerminatorKind::Call { target: Some(t), .. }) =
                        (flow.returns.get(&block), &body.basic_blocks[block].terminator().kind)
                    {
                        if *t == next { flow.apply(&mut out, def); }
                    }
                    for &def in flow.made.get(&body.terminator_loc(block)).into_iter().flatten() {
                        flow.apply(&mut out, def);
                    }
                    let entry = entries.entry(next).or_default();
                    let before = entry.len();
                    entry.extend(out);
                    changed |= entry.len() != before;
                }
            }
        }
        // Queries replay one local at a time. Index the same sets once
        // after convergence, including every definition's holes.
        flow.entry = entries.into_iter().map(|(block, set)| {
            let mut defs: Vec<_> = set.into_iter().collect();
            defs.sort_unstable_by_key(|(d, _)| flow.defs[*d].place.local);
            (block, defs)
        }).collect();
        flow
    }

    /// The reaching state after the statements before `upto` in `block`.
    fn through_statements(&self, block: BasicBlock, mut state: BTreeSet<Reach>, upto: usize, only: Option<Local>) -> BTreeSet<Reach> {
        for (statement_index, st) in self.body.basic_blocks[block].statements.iter().enumerate().take(upto) {
            match st.kind {
                StatementKind::StorageLive(local) | StatementKind::StorageDead(local) => {
                    state.retain(|(d, _)| self.defs[*d].place.local != local);
                }
                _ => {
                    for &def in self.made.get(&Location { block, statement_index }).into_iter().flatten() {
                        if only.is_none_or(|l| self.defs[def].place.local == l) { self.apply(&mut state, def); }
                    }
                }
            }
        }
        state
    }

    /// `disjoint`, with a union's fields overlapping.
    fn disjoint(&self, a: &Place<'tcx>, b: &Place<'tcx>) -> bool {
        disjoint_unless(a, b, |k| Place { local: a.local, projection: self.tcx.mk_place_elems(&a.projection[..k]) }
            .ty(self.body, self.tcx).ty.is_union())
    }

    /// One definition's effect: it kills what it overwrites and leaves a
    /// hole in what it overwrites part of.
    fn apply(&self, state: &mut BTreeSet<Reach>, def: usize) {
        let place = self.defs[def].place;
        let old = std::mem::take(state);
        for (d, mut holes) in old {
            let other = self.defs[d].place;
            if other.local != place.local || self.disjoint(&other, &place) {
                state.insert((d, holes));
            } else if encloses(&place, &other) {
                // Overwritten as a whole.
            } else {
                if !holes.iter().any(|&h| self.defs[h].place == place) {
                    holes.push(def);
                    holes.sort_unstable();
                }
                state.insert((d, holes));
            }
        }
        state.insert((def, Vec::new()));
    }

    /// The definitions that supply `place`'s value at `at`, or why none
    /// do completely.
    fn supplying(&self, place: Place<'tcx>, at: Location) -> Result<Vec<usize>, Unknown> {
        let state = self.state_before(at, place.local)?;
        let mut out = Vec::new();
        for (d, holes) in state {
            let def = &self.defs[d];
            if def.place.local != place.local || self.disjoint(&def.place, &place) { continue; }
            if !encloses(&def.place, &place) { return Err(Unknown::Partial(def.at)); }
            // Shadowed on this path by a later store into an enclosing part.
            if holes.iter().any(|&h| encloses(&self.defs[h].place, &place)) { continue; }
            if let Some(&h) = holes.iter().find(|&&h| !self.disjoint(&self.defs[h].place, &place)) {
                return Err(Unknown::Partial(self.defs[h].at));
            }
            out.push(d);
        }
        if out.is_empty() { Err(Unknown::NoDefinition) } else { Ok(out) }
    }

    /// The definitions that supply `place` at a MIR point (task A's
    /// `ValueId`): before a location, after a statement, or on a CFG edge
    /// (a call's return edge writes its destination there). After a
    /// terminator with several runtime successors the value depends on the
    /// edge taken: unknown.
    pub(crate) fn definitions_at(&self, place: Place<'tcx>, point: super::SegmentPoint) -> Result<Vec<(Location, DefKind)>, Unknown> {
        use super::SegmentPoint as P;
        let state = match point {
            P::Before(at) => self.state_before(at, place.local)?,
            P::After(at) if at.statement_index < self.body.basic_blocks[at.block].statements.len() =>
                self.state_before(Location { block: at.block, statement_index: at.statement_index + 1 }, place.local)?,
            P::After(at) => match runtime_successors(self.tcx, self.body, at.block)[..] {
                [next] => self.state_on_edge(at.block, next, place.local)?,
                _ => return Err(Unknown::NoDefinition),
            },
            P::Edge { from, to } => self.state_on_edge(from.block, to.block, place.local)?,
        };
        let mut out: Vec<(Location, DefKind)> = state.into_iter().map(|(d, _)| &self.defs[d])
            .filter(|def| def.place.local == place.local && !self.disjoint(&def.place, &place))
            .map(|def| (def.at, def.kind)).collect();
        out.sort();
        out.dedup();
        if out.is_empty() { Err(Unknown::NoDefinition) } else { Ok(out) }
    }

    // apply() never changes a definition of another local. Project the
    // fixed point before replay, including the holes of each definition.
    fn state_before(&self, at: Location, local: Local) -> Result<BTreeSet<Reach>, Unknown> {
        let entry = self.entry.get(&at.block).ok_or(Unknown::NoDefinition)?;
        let start = entry.partition_point(|(d, _)| self.defs[*d].place.local < local);
        let state = entry[start..].iter().take_while(|(d, _)| self.defs[*d].place.local == local).cloned().collect();
        Ok(self.through_statements(at.block, state, at.statement_index, Some(local)))
    }

    /// The reaching state on the edge from `block`'s terminator to `next`
    /// (the fixed point's own transfer for that edge).
    fn state_on_edge(&self, block: BasicBlock, next: BasicBlock, local: Local) -> Result<BTreeSet<Reach>, Unknown> {
        let mut out = self.state_before(self.body.terminator_loc(block), local)?;
        if let (Some(&def), TerminatorKind::Call { target: Some(t), .. }) =
            (self.returns.get(&block), &self.body.basic_blocks[block].terminator().kind)
        {
            if *t == next { self.apply(&mut out, def); }
        }
        for &def in self.made.get(&self.body.terminator_loc(block)).into_iter().flatten() {
            self.apply(&mut out, def);
        }
        Ok(out)
    }

    /// A source local: its place is where a value comes from. Statics
    /// always are; displayed bindings are in a transfer query. (A
    /// parameter's incoming value is its `Argument` definition, which a
    /// reassignment of a `mut` parameter kills.)
    fn is_source(&self, local: Local, stop: Stop<'_>) -> bool {
        matches!(self.body.local_decls[local].local_info(), rustc_middle::mir::LocalInfo::StaticRef { .. })
            || matches!(stop, Stop::At(locals) if locals.contains(&local))
    }

    fn source(place: Place<'tcx>) -> Provenance<'tcx> {
        Provenance::one(Traced { origin: Origin::Place(place), via: Vec::new(), copied: false, through: Vec::new(), coerced: false })
    }

    /// Where the value in `place` at `at` came from.
    pub(crate) fn value(&self, place: Place<'tcx>, at: Location, stop: Stop<'_>) -> Provenance<'tcx> {
        if !self.runs.contains(&at.block) { return Provenance::unknown(Unknown::NoDefinition); }
        if self.is_source(place.local, stop) { return Self::source(place); }
        // A read through a reference reads its referent.
        if let Some(k) = reference_deref(self.tcx, self.body, place) {
            let base = Place { local: place.local, projection: self.tcx.mk_place_elems(&place.projection[..k]) };
            return self.through_reference(base, &place.projection[k + 1..], at, stop, false);
        }
        let key = (place_key(place), at, stop.key());
        if let Some(done) = self.memo.borrow().get(&key) { return done.clone(); }
        if !self.active.borrow_mut().insert(key.clone()) { return Provenance::unknown(Unknown::Cycle); }
        let root = (place.local, at, key.2);
        let laps = {
            let roots = self.active_roots.borrow();
            roots.get(&root).is_some_and(|lens| lens.iter().any(|&l| l < place.projection.len()))
        };
        if laps || self.active.borrow().len() > MAX_VALUE_DEPTH {
            self.active.borrow_mut().remove(&key);
            return Provenance::unknown(Unknown::Cycle);
        }
        self.active_roots.borrow_mut().entry(root).or_default().push(place.projection.len());
        let result = match self.supplying(place, at) {
            Err(why) => Provenance::unknown(why),
            Ok(defs) => {
                let mut out = Provenance::default();
                for d in defs {
                    let def = &self.defs[d];
                    let rest = &place.projection[def.place.projection.len()..];
                    out.add(self.through_def(def, rest, place, at, stop).map(|t| t.via.insert(0, def.at)));
                }
                out
            }
        };
        self.active.borrow_mut().remove(&key);
        if let Some(lens) = self.active_roots.borrow_mut().get_mut(&root) { lens.pop(); }
        self.memo.borrow_mut().insert(key, result.clone());
        result
    }

    /// `(*base).rest`, read at `at` (`place`: as a place, not its value):
    /// through each reference `base` may hold.
    fn through_reference(&self, base: Place<'tcx>, rest: &[PlaceElem<'tcx>], at: Location, stop: Stop<'_>, place: bool) -> Provenance<'tcx> {
        let key = (place_key(base), at, stop.key(), place);
        if self.resolving.borrow().len() >= MAX_VALUE_DEPTH || !self.resolving.borrow_mut().insert(key.clone()) {
            return Provenance::unknown(Unknown::Cycle);
        }
        let result = self.follow_reference(base, rest, at, stop, place);
        self.resolving.borrow_mut().remove(&key);
        result
    }

    fn follow_reference(&self, base: Place<'tcx>, rest: &[PlaceElem<'tcx>], at: Location, stop: Stop<'_>, place: bool) -> Provenance<'tcx> {
        let traced = |origin| Provenance::one(Traced { origin, via: Vec::new(), copied: false, through: Vec::new(), coerced: false });
        let reference = self.value(base, at, stop);
        let mut out = Provenance { alternatives: Vec::new(), unknown: reference.unknown.clone() };
        for t in reference.alternatives {
            let next = match &t.origin {
                Origin::Borrow { at: issued, referent, .. } => {
                    let issued = *issued;
                    let next = match &**referent {
                        Origin::Place(p) | Origin::Temporary(p) if !place => self.value(p.project_deeper(rest, self.tcx), at, stop),
                        // (The place the borrow was taken of is the one it
                        // named where it was issued: `old = &mut *slot; slot =
                        // next;` leaves old pointing where slot pointed then,
                        // cx-rv3-lfC W1.)
                        Origin::Place(p) => self.place_of(p.project_deeper(rest, self.tcx), issued, stop),
                        Origin::Temporary(p) => traced(Origin::Temporary(p.project_deeper(rest, self.tcx))),
                        Origin::CallResult { call, projection } => {
                            let mut projection = projection.clone();
                            projection.extend_from_slice(rest);
                            traced(Origin::CallResult { call: *call, projection })
                        }
                        // A reborrow of a constant reference's data.
                        Origin::Constant { at: c } if place && rest.is_empty() => traced(Origin::Constant { at: *c }),
                        _ => Provenance::unknown(Unknown::Projection(issued)),
                    };
                    next.map(|n| n.through.insert(0, issued))
                }
                // A returned reference: the place it points to is part of the result.
                Origin::CallResult { call, projection } => {
                    let mut projection = projection.clone();
                    projection.push(ProjectionElem::Deref);
                    projection.extend_from_slice(rest);
                    traced(Origin::CallResult { call: *call, projection })
                }
                // A source reference: its referent is named through it (`*r`).
                Origin::Place(p) => traced(Origin::Place(p.project_deeper(&[ProjectionElem::Deref], self.tcx).project_deeper(rest, self.tcx))),
                // A constant reference (`"hi"`, a promoted `&5`): its data.
                Origin::Constant { at: c } if place && rest.is_empty() => traced(Origin::Constant { at: *c }),
                _ => Provenance::unknown(Unknown::Projection(at)),
            };
            out.add(next.map(|n| {
                n.via.splice(0..0, t.via.iter().copied());
                n.through.splice(0..0, t.through.iter().copied());
                n.coerced |= t.coerced;
            }));
        }
        out
    }

    /// Quote only a literal index operand in its compiler temporary.
    fn constant_index(&self, index: Local, at: Location) -> Option<usize> {
        if self.body.local_decls[index].is_user_variable() { return None; }
        let traced = self.value(Place::from(index), at, Stop::Contents).definite().cloned()?;
        let Origin::Constant { at: c } = traced.origin else { return None };
        let Some(StatementKind::Assign(a)) = self.body.basic_blocks[c.block].statements.get(c.statement_index).map(|s| &s.kind) else { return None };
        let Rvalue::Use(Operand::Constant(constant)) = &a.1 else { return None };
        if a.0.as_local() != Some(index) { return None; }
        usize::try_from(constant.const_.try_to_scalar_int()?.to_bits_unchecked()).ok()
    }

    fn through_def(&self, def: &Def<'tcx>, rest: &[PlaceElem<'tcx>], read: Place<'tcx>, read_at: Location, stop: Stop<'_>) -> Provenance<'tcx> {
        let at = def.at;
        let traced = |origin| Provenance::one(Traced { origin, via: Vec::new(), copied: false, through: Vec::new(), coerced: false });
        match def.kind {
            DefKind::Argument => return traced(Origin::Place(read)),
            DefKind::Clobber => return Provenance::unknown(Unknown::Clobbered(at)),
            DefKind::Opaque => return Provenance::unknown(Unknown::Opaque(at)),
            DefKind::CallReturn => return traced(Origin::CallResult { call: at, projection: rest.to_vec() }),
            DefKind::Assign => {}
            DefKind::Through => match def.from {
                super::slot_writes::WriteFrom::Rvalue => {}
                // (The other slot's value before the call: `at` is the call.)
                super::slot_writes::WriteFrom::Slot(other) => return self.value(other.project_deeper(rest, self.tcx), at, stop),
                super::slot_writes::WriteFrom::Argument(i) => {
                    let TerminatorKind::Call { args, .. } = &self.body.basic_blocks[at.block].terminator().kind
                        else { return Provenance::unknown(Unknown::Opaque(at)) };
                    return match args.get(i).map(|a| &a.node) {
                        Some(Operand::Copy(p)) => self.value(p.project_deeper(rest, self.tcx), at, stop).map(|t| t.copied = true),
                        Some(Operand::Move(p)) => self.value(p.project_deeper(rest, self.tcx), at, stop),
                        Some(Operand::Constant(_)) if rest.is_empty() => traced(Origin::Constant { at }),
                        _ => Provenance::unknown(Unknown::Projection(at)),
                    };
                }
            },
        }
        let Some(StatementKind::Assign(assign)) = self.body.basic_blocks[at.block].statements.get(at.statement_index).map(|s| &s.kind)
            else { return Provenance::unknown(Unknown::Opaque(at)) };
        let operand = |op: &Operand<'tcx>, rest: &[PlaceElem<'tcx>]| match op {
            Operand::Copy(p) => self.value(p.project_deeper(rest, self.tcx), at, stop).map(|t| t.copied = true),
            Operand::Move(p) => self.value(p.project_deeper(rest, self.tcx), at, stop),
            Operand::Constant(_) if rest.is_empty() => traced(Origin::Constant { at }),
            _ => Provenance::unknown(Unknown::Projection(at)),
        };
        match &assign.1 {
            Rvalue::Use(op) => operand(op, rest),
            Rvalue::CopyForDeref(p) => operand(&Operand::Copy(*p), rest),
            Rvalue::Ref(_, kind, p) if !matches!(kind, BorrowKind::Fake(_)) => match rest {
                // (A read through the reference is resolved by `value` before
                // it reaches the reference's definition.)
                [] => {
                    let mutable = matches!(kind, BorrowKind::Mut { .. });
                    self.place_of(*p, at, stop).map(|t| {
                        let referent = std::mem::replace(&mut t.origin, Origin::Constant { at });
                        t.origin = Origin::Borrow { at, mutable, referent: Box::new(referent) };
                    })
                }
                _ => Provenance::unknown(Unknown::Projection(at)),
            },
            Rvalue::RawPtr(..) => Provenance::unknown(Unknown::RawPointer(at)),
            // A pointer coercion (`&[T; N]` to `&[T]`, `Box<T>` to `Box<dyn Tr>`)
            // keeps the pointer's referent or allocation.
            Rvalue::Cast(CastKind::PointerCoercion(..), op, _) => operand(op, rest).map(|t| t.coerced = true),
            Rvalue::Aggregate(kind, ops) => {
                use rustc_middle::mir::AggregateKind;
                if rest.is_empty() { return traced(Origin::New { at, what: "aggregate" }); }
                let rest = match (&**kind, rest) {
                    (AggregateKind::Adt(def, variant, ..), [ProjectionElem::Downcast(_, v), rest @ ..])
                        if self.tcx.adt_def(*def).is_enum() => if v == variant { rest } else { return Provenance::unknown(Unknown::Absent(at)) },
                    (AggregateKind::Adt(def, ..), _) if self.tcx.adt_def(*def).is_enum() => return Provenance::unknown(Unknown::Projection(at)),
                    (_, rest) => rest,
                };
                let (index, rest) = match (&**kind, rest) {
                    (AggregateKind::Adt(_, _, _, _, Some(active)), [ProjectionElem::Field(field, _), rest @ ..]) if field == active => (0, rest),
                    (_, [ProjectionElem::Field(field, _), rest @ ..]) => (field.index(), rest),
                    (AggregateKind::Array(_), [ProjectionElem::ConstantIndex { offset, from_end, .. }, rest @ ..]) => {
                        let index = if *from_end { ops.len().checked_sub(*offset as usize) } else { Some(*offset as usize) };
                        match index { Some(i) => (i, rest), None => return Provenance::unknown(Unknown::Projection(at)) }
                    }
                    // A direct index operand in a compiler temporary
                    // (`items[0]`); any other index is not known.
                    (AggregateKind::Array(_), [ProjectionElem::Index(index), rest @ ..]) => match self.constant_index(*index, read_at) {
                        Some(i) => (i, rest),
                        None => return Provenance::unknown(Unknown::Projection(at)),
                    },
                    _ => return Provenance::unknown(Unknown::Projection(at)),
                };
                match ops.iter().nth(index) {
                    Some(op) => operand(op, rest),
                    None => Provenance::unknown(Unknown::Projection(at)),
                }
            }
            // (txp1 item 6: the result of an overflow-checked operator, `n * 2`
            // in a debug build: field 0 of its `(value, overflowed)` pair.)
            Rvalue::BinaryOp(op, _) if matches!(op, rustc_middle::mir::BinOp::AddWithOverflow | rustc_middle::mir::BinOp::SubWithOverflow
                    | rustc_middle::mir::BinOp::MulWithOverflow)
                && matches!(rest, [ProjectionElem::Field(f, _)] if f.index() == 0) => traced(Origin::New { at, what: "operator" }),
            rv if rest.is_empty() => traced(Origin::New { at, what: match rv {
                Rvalue::Cast(..) => "cast",
                Rvalue::BinaryOp(..) | Rvalue::UnaryOp(..) => "operator",
                Rvalue::Repeat(..) => "repeat",
                Rvalue::Discriminant(..) => "discriminant",
                _ => "value",
            } }),
            _ => Provenance::unknown(Unknown::Projection(at)),
        }
    }

    /// The place `place` denotes at `at`: itself when it has no
    /// dereference (a temporary stays a temporary), else the referent of
    /// the reference it reads through.
    pub(crate) fn place_of(&self, place: Place<'tcx>, at: Location, stop: Stop<'_>) -> Provenance<'tcx> {
        if self.is_source(place.local, stop) { return Self::source(place); }
        let Some(k) = reference_deref(self.tcx, self.body, place) else {
            let origin = if self.body.local_decls[place.local].is_user_variable() { Origin::Place(place) } else { Origin::Temporary(place) };
            return Provenance::one(Traced { origin, via: Vec::new(), copied: false, through: Vec::new(), coerced: false });
        };
        let base = Place { local: place.local, projection: self.tcx.mk_place_elems(&place.projection[..k]) };
        self.through_reference(base, &place.projection[k + 1..], at, stop, true)
    }

    /// Complete, typed referents of a reference value. This interprets the
    /// same reaching definitions as transfers; it never uses region membership
    /// or a loan's first holder as evidence about a pointer's contents.
    pub(crate) fn reference_targets(&self, place: Place<'tcx>, at: Location,
        calls: &super::call_relationships::CallRelationships) -> ReferenceTargets<'tcx> {
        self.reference_targets_inner(place, at, calls, &mut Walk::default())
    }

    /// Reference-valued components of a product or enum, selected by typed
    /// MIR projections. Opaque library storage (including PhantomData) is not
    /// a collection of reference values merely because its type has a region.
    /// None for a value with more than `MAX_SLOTS` of them (`reference_slots`).
    pub(crate) fn reference_components(&self, place: Place<'tcx>, at: Location,
        calls: &super::call_relationships::CallRelationships) -> Vec<(Place<'tcx>, ReferenceTargets<'tcx>)> {
        use rustc_middle::ty::TyKind;
        let mut work = vec![place];
        let mut references = Vec::new();
        let mut holds = super::direct_holders::HoldsReference::default();
        while let Some(p) = work.pop() {
            let ty = p.ty(self.body, self.tcx).ty;
            if !holds.any(self.tcx, self.body, ty) { continue; }
            match *ty.kind() {
                TyKind::Ref(..) if references.len() == super::direct_holders::MAX_SLOTS => return Vec::new(),
                TyKind::Ref(..) => references.push(p),
                TyKind::Tuple(fields) => for (i, ty) in fields.iter().enumerate() {
                    work.push(p.project_deeper(&[ProjectionElem::Field(i.into(), ty)], self.tcx));
                },
                TyKind::Closure(_, args) => for (i, ty) in args.as_closure().upvar_tys().iter().enumerate() {
                    work.push(p.project_deeper(&[ProjectionElem::Field(i.into(), ty)], self.tcx));
                },
                TyKind::Adt(def, args) if def.did().is_local()
                    || self.tcx.is_diagnostic_item(rustc_span::sym::Option, def.did())
                    || self.tcx.is_diagnostic_item(rustc_span::sym::Result, def.did()) => {
                    if def.is_union() { continue; }
                    for (v, variant) in def.variants().iter_enumerated() {
                        let base = if def.is_enum() { p.project_deeper(&[ProjectionElem::Downcast(Some(variant.name), v)], self.tcx) } else { p };
                        for (i, field) in variant.fields.iter_enumerated() {
                            work.push(base.project_deeper(&[ProjectionElem::Field(i, crate::facts::type_parts::field_ty(self.tcx, self.body, field, args))], self.tcx));
                        }
                    }
                }
                TyKind::Array(_, size) => if let Some(n) = size.try_to_target_usize(self.tcx)
                    .filter(|n| *n <= super::schema::MAX_NAMED_ARRAY_LEN as u64) {
                    for offset in 0..n {
                        work.push(p.project_deeper(&[ProjectionElem::ConstantIndex { offset, min_length: n, from_end: false }], self.tcx));
                    }
                },
                _ => {}
            }
        }
        references.into_iter().map(|p| (p, self.reference_targets(p, at, calls))).collect()
    }

    fn reference_targets_inner(&self, place: Place<'tcx>, at: Location,
        calls: &super::call_relationships::CallRelationships, walk: &mut Walk) -> ReferenceTargets<'tcx> {
        if !walk.enter(at, place_key(place)) { return ReferenceTargets::unknown("cycle"); }
        let provenance = self.value(place, at, Stop::Contents);
        let mut out = ReferenceTargets::default();
        for why in provenance.unknown {
            // A reference read from an enum payload can only run on a path
            // with that payload. Absence is distinct from an unknown source.
            if matches!(why, Unknown::Absent(_)) { out.absent = true; continue; }
            if let Unknown::Clobbered(write) = why {
                if self.iterator_advance(place, write) {
                    // next changes a slice iterator's position, not the origin
                    // of its remaining elements. A back-edge through that
                    // preserving operation contributes no new target. Other
                    // writes and opaque iterator constructors stay unknown.
                    if !walk.in_progress(write, &place_key(place)) {
                        out.add(self.reference_targets_inner(place, write, calls, walk));
                    }
                    continue;
                }
            }
            out.unknown.insert(match why {
                Unknown::NoDefinition => "no definition",
                Unknown::Clobbered(_) => "written through a borrow",
                Unknown::Partial(_) => "partly stored",
                Unknown::Opaque(_) => "opaque store",
                Unknown::Cycle => "cycle",
                Unknown::Projection(_) => "projection",
                Unknown::Absent(_) => unreachable!(),
                Unknown::RawPointer(_) => "raw pointer",
            });
        }
        for traced in provenance.alternatives {
            out.add(match traced.origin {
                Origin::Borrow { at: issued, referent, .. } => {
                    let mut targets = self.target_address(&referent, calls, walk);
                    if let Some(StatementKind::Assign(a)) = self.body[issued.block].statements.get(issued.statement_index).map(|s| &s.kind) {
                        if let Rvalue::Ref(_, _, borrowed) = a.1 {
                            if reference_deref(self.tcx, self.body, borrowed).is_some() {
                                for target in &mut targets.targets {
                                    if target.place != borrowed { target.reborrow = Some(borrowed); }
                                }
                            }
                        }
                    }
                    targets
                }
                Origin::Place(p) if p.ty(self.body, self.tcx).ty.is_ref() =>
                    ReferenceTargets::one(self.tcx.mk_place_deref(p)),
                Origin::CallResult { call, projection } => self.call_targets(call, &projection, calls, walk),
                Origin::Constant { at } => ReferenceTargets::constant(at),
                _ => ReferenceTargets::unknown("not a reference origin"),
            });
        }
        walk.leave();
        out
    }

    fn iterator_advance(&self, place: Place<'tcx>, at: Location) -> bool {
        let TerminatorKind::Call { func, args, .. } = &self.body[at.block].terminator().kind else { return false };
        let Some((def, generics)) = func.const_fn_def() else { return false };
        if !self.tcx.is_lang_item(def, rustc_hir::LangItem::IteratorNext) { return false; }
        let Ok(Some(instance)) = rustc_middle::ty::Instance::try_resolve(self.tcx, self.body.typing_env(self.tcx), def,
            self.tcx.erase_and_anonymize_regions(generics)) else { return false };
        let id = instance.def_id();
        if id.is_local() || !matches!(self.tcx.crate_name(id.krate).as_str(), "core" | "alloc" | "std") { return false; }
        let Some(receiver) = args.first().and_then(|a| a.node.place()) else { return false };
        let address = self.place_of(self.tcx.mk_place_deref(receiver), at, Stop::Contents);
        address.definite().is_some_and(|t| matches!(t.origin, Origin::Place(p) | Origin::Temporary(p) if p == place))
    }

    fn target_address(&self, origin: &Origin<'tcx>, calls: &super::call_relationships::CallRelationships,
        walk: &mut Walk) -> ReferenceTargets<'tcx> {
        match origin {
            Origin::Place(p) | Origin::Temporary(p) => ReferenceTargets::one(*p),
            Origin::CallResult { call, projection } => {
                let Some(deref) = projection.iter().position(|p| *p == ProjectionElem::Deref) else {
                    return ReferenceTargets::unknown("borrow of a call result");
                };
                let mut out = self.call_targets(*call, &projection[..deref], calls, walk);
                let suffix = &projection[deref + 1..];
                if !suffix.is_empty() {
                    for target in &mut out.targets {
                        // A view's precise element is unknown: an element
                        // of it (`[x1, ..]` of `&v[..]`) is still data within
                        // the view's collection, but it cannot be used to
                        // read a reference field from that element.
                        let elements = suffix.iter().all(|p| matches!(p,
                            ProjectionElem::ConstantIndex { .. } | ProjectionElem::Index(_) | ProjectionElem::Subslice { .. }));
                        if target.within && elements { continue; }
                        if target.within || suffix.contains(&ProjectionElem::Deref) {
                            return ReferenceTargets::unknown("projection through a view");
                        }
                        target.place = target.place.project_deeper(suffix, self.tcx);
                    }
                }
                out
            }
            // (A reborrow of a constant reference, `&*_t` with `_t = const
            // "b"`: the constant's data.)
            Origin::Constant { at } => ReferenceTargets::constant(*at),
            _ => ReferenceTargets::unknown("unnamed referent"),
        }
    }

    /// The referents of the reference at `path` in the result of the call
    /// at `call`.
    fn call_targets(&self, call: Location, path: &[PlaceElem<'tcx>],
        calls: &super::call_relationships::CallRelationships, walk: &mut Walk) -> ReferenceTargets<'tcx> {
        if !walk.enter_call(call, path) { return ReferenceTargets::unknown("cycle"); }
        let out = self.call_result_targets(call, path, calls, walk);
        walk.leave_call();
        out
    }

    fn call_result_targets(&self, call: Location, path: &[PlaceElem<'tcx>],
        calls: &super::call_relationships::CallRelationships, walk: &mut Walk) -> ReferenceTargets<'tcx> {
        use super::call_relationships::{Projection, ReturnSource};
        use rustc_middle::ty::TyKind;
        use rustc_span::{sym, Symbol};
        let tcx = self.tcx;
        let body = self.body;
        let TerminatorKind::Call { func, args, destination, .. } = &body[call.block].terminator().kind else {
            return ReferenceTargets::unknown("not a call");
        };
        let Some((def, generics)) = func.const_fn_def() else { return ReferenceTargets::unknown("indirect call"); };
        let result_ty = destination.project_deeper(path, tcx).ty(body, tcx).ty;
        let receiver = args.first().and_then(|a| a.node.place());
        let receiver_targets = |walk: &mut Walk| receiver.map_or_else(
            || ReferenceTargets::unknown("constant receiver"),
            |p| self.reference_targets_inner(p, call, calls, walk));
        if path.is_empty() && tcx.is_diagnostic_item(Symbol::intern("convert_identity"), def) {
            return receiver_targets(walk);
        }
        let standard = rustc_middle::ty::Instance::try_resolve(tcx, body.typing_env(tcx), def,
            tcx.erase_and_anonymize_regions(generics)).ok().flatten().is_some_and(|instance| {
                let id = instance.def_id();
                !id.is_local() && matches!(tcx.crate_name(id.krate).as_str(), "core" | "alloc" | "std")
            });
        let receiver_ty = receiver.map(|p| p.ty(body, tcx).ty).and_then(|ty| ty.builtin_deref(true));
        let string = receiver_ty.and_then(|ty| ty.ty_adt_def()).is_some_and(|d| tcx.is_lang_item(d.did(), rustc_hir::LangItem::String));
        let vec = receiver_ty.and_then(|ty| ty.ty_adt_def()).is_some_and(|d| tcx.is_diagnostic_item(sym::Vec, d.did()));
        let slice = receiver_ty.is_some_and(|ty| matches!(ty.kind(), TyKind::Slice(_) | TyKind::Array(..) | TyKind::Str));
        let protocol = super::draw_model::call_protocol(tcx, func);
        if path.is_empty() && standard && protocol == Some("deref") {
            let mut out = receiver_targets(walk);
            if receiver_ty.is_some_and(|ty| ty.is_box()) {
                for target in &mut out.targets {
                    if target.within { return ReferenceTargets::unknown("box in a view"); }
                    target.place = tcx.mk_place_deref(target.place);
                }
            } else if string || vec {
                for target in &mut out.targets { target.within = true; }
            } else { return ReferenceTargets::unknown("unsupported deref"); }
            return out;
        }
        if path.is_empty() && (tcx.is_diagnostic_item(Symbol::intern("string_as_str"), def)
            || standard && protocol == Some("index") && (string || vec || slice)) {
            let mut out = receiver_targets(walk);
            for target in &mut out.targets { target.within = true; }
            return out;
        }
        // These inherent slice methods return a view into the receiver.
        // Identity is the resolved library definition plus its impl type,
        // never a user function with the same spelling.
        let inherent = standard && tcx.impl_of_assoc(def).is_some_and(|imp| tcx.impl_opt_trait_ref(imp).is_none());
        let name = tcx.item_name(def);
        let option_payload = matches!(path, [ProjectionElem::Downcast(_, v), ProjectionElem::Field(f, _)]
            if v.index() == 1 && f.index() == 0)
            && destination.ty(body, tcx).ty.ty_adt_def().is_some_and(|d| tcx.is_diagnostic_item(sym::Option, d.did()));
        if standard && tcx.is_lang_item(def, rustc_hir::LangItem::IteratorNext) && option_payload {
            let Some(receiver) = receiver else { return ReferenceTargets::unknown("iterator receiver"); };
            let places = self.place_of(tcx.mk_place_deref(receiver), call, Stop::Contents);
            let Some(all) = places.complete() else { return ReferenceTargets::unknown("iterator receiver address"); };
            let mut out = ReferenceTargets::default();
            for traced in all {
                match traced.origin {
                    Origin::Place(p) | Origin::Temporary(p) => out.add(self.reference_targets_inner(p, call, calls, walk)),
                    _ => { out.unknown.insert("iterator receiver address"); }
                }
            }
            // A reference to an iterator is not its element provenance. In
            // particular std's Iterator impl for &mut I only forwards next;
            // its receiver address does not establish the yielded referent.
            if !out.iterator { return ReferenceTargets::unknown("iterator origin not established"); }
            out.iterator = false;
            return out;
        }
        if path.is_empty() && (tcx.is_diagnostic_item(Symbol::intern("slice_iter"), def)
            || inherent && slice && name.as_str() == "iter_mut") {
            let mut out = receiver_targets(walk);
            for target in &mut out.targets { target.within = true; }
            out.iterator = true;
            return out;
        }
        if path.is_empty() && standard && tcx.is_lang_item(def, rustc_hir::LangItem::IntoIterIntoIter) {
            // An owned array's IntoIter yields its stored elements. Read
            // every reference element at the consuming call; region
            // membership alone cannot establish these referents.
            if let Some(receiver) = receiver {
                if let TyKind::Array(element, size) = receiver.ty(body, tcx).ty.kind() {
                    if element.is_ref() {
                        if let Some(n) = size.try_to_target_usize(tcx)
                            .filter(|n| *n <= super::schema::MAX_NAMED_ARRAY_LEN as u64) {
                            let mut out = ReferenceTargets::default();
                            for offset in 0..n {
                                let part = receiver.project_deeper(&[ProjectionElem::ConstantIndex {
                                    offset, min_length: n, from_end: false,
                                }], tcx);
                                out.add(self.reference_targets_inner(part, call, calls, walk));
                            }
                            out.iterator = true;
                            return out;
                        }
                    }
                }
            }
            if receiver.is_some_and(|p| tcx.erase_and_anonymize_regions(p.ty(body, tcx).ty)
                == tcx.erase_and_anonymize_regions(result_ty)) || slice || vec {
                let mut out = receiver_targets(walk);
                if !slice && !vec && !out.iterator {
                    return ReferenceTargets::unknown("iterator origin not established");
                }
                for target in &mut out.targets { target.within = true; }
                out.iterator = true;
                return out;
            }
        }
        if inherent && (slice && option_payload && matches!(name.as_str(), "first" | "first_mut" | "last" | "last_mut")
            || path.is_empty() && vec && matches!(name.as_str(), "as_slice" | "as_mut_slice")) {
            let mut out = receiver_targets(walk);
            for target in &mut out.targets { target.within = true; }
            return out;
        }
        if tcx.is_diagnostic_item(Symbol::intern("option_unwrap"), def) {
            if let Some(receiver) = receiver {
                let steps = [Projection::Variant(1), Projection::Field(0)];
                if let Some(payload) = super::call_relationships::project(tcx, body, receiver, &steps) {
                    return self.reference_targets_inner(payload.project_deeper(path, tcx), call, calls, walk);
                }
            }
        }
        if inherent && receiver_ty.and_then(|ty| ty.ty_adt_def())
            .is_some_and(|adt| tcx.is_diagnostic_item(sym::Option, adt.did())) {
            if let Some(receiver) = receiver {
                let source = tcx.mk_place_deref(receiver);
                if name.as_str() == "take" && !path.is_empty() {
                    return self.reference_targets_inner(source.project_deeper(path, tcx), call, calls, walk);
                }
                if option_payload && matches!(name.as_str(), "as_ref" | "as_mut") {
                    let Some(payload) = super::call_relationships::project(tcx, body, source,
                        &[Projection::Variant(1), Projection::Field(0)]) else { return ReferenceTargets::unknown("option payload"); };
                    let provenance = self.place_of(payload, call, Stop::Contents);
                    let mut out = ReferenceTargets::default();
                    if !provenance.unknown.is_empty() { out.unknown.insert("option receiver address"); }
                    for traced in provenance.alternatives { out.add(self.target_address(&traced.origin, calls, walk)); }
                    return out;
                }
            }
        }
        let Some(steps) = super::call_relationships::projection(path) else { return ReferenceTargets::unknown("call result projection"); };
        let sources = calls.call(call).and_then(|c| if steps.is_empty() { c.return_sources.clone() }
            else { c.return_payloads.iter().find(|p| p.projection == steps).map(|p| p.sources.clone()) })
            .or_else(|| super::call_relationships::result_slot_sources(tcx, func, &steps));
        let Some(sources) = sources else {
            // No summary of a body: a standard library callee's signature
            // says what the result can point into (`get_mut(&mut self, ..)
            // -> Option<&mut T>`: what self points to), never which part of
            // it. (This crate's trait impls may return other data.)
            let Some(tie) = super::call_stores::result_ties(tcx, body, func, args, *destination, &steps)
                .filter(|tie| tie.library && !tie.referents.is_empty()) else {
                return ReferenceTargets::unknown("call result without a summary");
            };
            let mut out = ReferenceTargets::default();
            for index in tie.referents {
                let Some(arg) = args.get(index).and_then(|a| a.node.place()) else {
                    out.unknown.insert("constant argument");
                    continue;
                };
                let mut targets = self.reference_targets_inner(arg, call, calls, walk);
                for target in &mut targets.targets { target.within = true; }
                targets.iterator = false;
                out.add(targets);
            }
            return out;
        };
        let mut out = ReferenceTargets::default();
        for source in sources {
            let (source, view) = match source {
                ReturnSource::Input { index, projection, string_contents, within } => {
                    let source = args.get(index).and_then(|a| a.node.place())
                        .and_then(|p| super::call_relationships::project(tcx, body, p, &projection));
                    (source, string_contents || within)
                }
                ReturnSource::Capture { field, projection } => {
                    let source = receiver.and_then(|p| {
                        let p = if p.ty(body, tcx).ty.is_ref() { tcx.mk_place_deref(p) } else { p };
                        let TyKind::Closure(_, args) = p.ty(body, tcx).ty.kind() else { return None };
                        let ty = *args.as_closure().upvar_tys().get(field)?;
                        super::call_relationships::project(tcx, body,
                            p.project_deeper(&[ProjectionElem::Field(field.into(), ty)], tcx), &projection)
                    });
                    (source, false)
                }
                ReturnSource::Absent => { out.absent = true; continue; }
                ReturnSource::Constant => { out.unknown.insert("constant call result"); continue; }
                ReturnSource::Unknown => { out.unknown.insert("incomplete call summary"); continue; }
            };
            let Some(source) = source else { out.unknown.insert("call input projection"); continue; };
            let erase = |ty| tcx.erase_and_anonymize_regions(ty);
            let source_ty = source.ty(body, tcx).ty;
            let mut targets = if erase(source_ty) == erase(result_ty) || view && source_ty.is_ref() {
                self.reference_targets_inner(source, call, calls, walk)
            } else if result_ty.builtin_deref(true).is_some_and(|ty| erase(ty) == erase(source_ty)) || view {
                let provenance = self.place_of(source, call, Stop::Contents);
                let mut targets = ReferenceTargets::default();
                if !provenance.unknown.is_empty() { targets.unknown.insert("call input address"); }
                for traced in provenance.alternatives { targets.add(self.target_address(&traced.origin, calls, walk)); }
                targets
            } else { ReferenceTargets::unknown("call input type") };
            if view { for target in &mut targets.targets { target.within = true; } }
            out.add(targets);
        }
        out
    }

    /// Where the whole result of the call at `call` (or a reborrow of the
    /// reference it returned, `&*r`) is in the value of `place` at `at`, on
    /// the paths from that call: the value itself, or a component of the
    /// new aggregates built around it, by operand index from the outside in.
    /// A cast makes a new value and cannot preserve whole-result identity.
    pub(crate) fn contains_result(&self, place: Place<'tcx>, at: Location, call: Location, stop: Stop<'_>) -> Option<Containment> {
        let provenance = self.value(place, at, stop);
        provenance.alternatives.iter().find_map(|t| match &t.origin {
            Origin::CallResult { call: c, projection } if *c == call && projection.is_empty() =>
                Some(Containment { path: Vec::new() }),
            Origin::Borrow { referent, .. } if matches!(&**referent,
                Origin::CallResult { call: c, projection } if *c == call && projection.as_slice() == [ProjectionElem::Deref]) =>
                Some(Containment { path: Vec::new() }),
            Origin::New { at: built, what: "aggregate" } => self.operands(*built).into_iter().find_map(|(i, op)| {
                let mut inner = self.contains_result(op, *built, call, stop)?;
                inner.path.insert(0, i);
                Some(inner)
            }),
            _ => None,
        })
    }

    /// The operand places a statement or call at `at` reads, by operand index.
    pub(crate) fn operands(&self, at: Location) -> Vec<(usize, Place<'tcx>)> {
        let data = &self.body.basic_blocks[at.block];
        let places = |ops: &mut dyn Iterator<Item = &Operand<'tcx>>| ops.enumerate().filter_map(|(i, op)| Some((i, op.place()?))).collect();
        match data.statements.get(at.statement_index).map(|s| &s.kind) {
            Some(StatementKind::Assign(a)) => match &a.1 {
                Rvalue::Use(op) | Rvalue::Cast(_, op, _) | Rvalue::UnaryOp(_, op) | Rvalue::Repeat(op, _) => places(&mut std::iter::once(op)),
                Rvalue::BinaryOp(_, ops) => places(&mut [&ops.0, &ops.1].into_iter()),
                Rvalue::Aggregate(_, ops) => places(&mut ops.iter()),
                Rvalue::Ref(_, _, p) | Rvalue::CopyForDeref(p) => vec![(0, *p)],
                _ => Vec::new(),
            },
            Some(_) => Vec::new(),
            None => match &data.terminator().kind {
                TerminatorKind::Call { args, .. } => places(&mut args.iter().map(|a| &a.node)),
                _ => Vec::new(),
            },
        }
    }

    /// Whether the value at `place` derives from the reference the borrow
    /// at `issue` made: the reference itself, a copy of it, or a reborrow
    /// through it, on some path.
    pub(crate) fn carries(&self, place: Place<'tcx>, at: Location, issue: Location, stop: Stop<'_>) -> bool {
        self.carries_inner(place, at, issue, stop, Calls::Protocols, &mut Seen::default())
    }

    /// Whether every value `place` can hold at `at` carries the loan issued
    /// at `issue`, following any call whose signature ties its result to
    /// an argument that carries it (`r = id(&s)`): the place holds that
    /// loan on each path, as the borrow checker counts it.
    pub(crate) fn always_carries(&self, place: Place<'tcx>, at: Location, issue: Location, stop: Stop<'_>) -> bool {
        let provenance = self.value(place, at, stop);
        provenance.complete().is_some_and(|values| values.iter()
            .all(|t| self.traced_carries(t, issue, stop, Calls::Signatures, &mut Seen::default())))
    }

    /// r57k2 B1: whether `place`'s values at `at` are all traced and some
    /// carry the loan issued at `issue` while others don't (following
    /// calls by signature, as `always_carries`): which reference the place
    /// holds there depends on the path (`let mut r = &t; if c { r = &s; }`
    /// at a later read of r). Such a holder uses the loan only on the
    /// paths whose value carries it.
    pub(crate) fn carries_on_some_paths(&self, place: Place<'tcx>, at: Location, issue: Location, stop: Stop<'_>) -> bool {
        let provenance = self.value(place, at, stop);
        provenance.complete().is_some_and(|values| {
            let carried: Vec<bool> = values.iter()
                .map(|t| self.traced_carries(t, issue, stop, Calls::Signatures, &mut Seen::default())).collect();
            carried.iter().any(|&c| c) && carried.iter().any(|&c| !c)
        })
    }

    /// txfix16: whether no value `place` can hold at `at` carries the loan
    /// issued at `issue`, following any call whose signature ties its
    /// result to an argument that carries it: the place holds no reference
    /// of that loan on any path. False where a value can't be traced.
    pub(crate) fn never_carries(&self, place: Place<'tcx>, at: Location, issue: Location, stop: Stop<'_>) -> bool {
        let provenance = self.value(place, at, stop);
        provenance.complete().is_some_and(|values| !values.is_empty() && !values.iter()
            .any(|t| self.traced_carries(t, issue, stop, Calls::Signatures, &mut Seen::default())))
    }

    /// `always_carries`, where each value is a borrow of a temporary that
    /// carries the loan: the reference holds it only through what it points
    /// to (`it = &mut v.iter()`).
    pub(crate) fn carries_through_referent(&self, place: Place<'tcx>, at: Location, issue: Location, stop: Stop<'_>) -> bool {
        let provenance = self.value(place, at, stop);
        provenance.complete().is_some_and(|values| values.iter().all(|t| !t.through.contains(&issue)
            && matches!(&t.origin, Origin::Borrow { at, referent, .. } if *at != issue
                && matches!(&**referent, Origin::Temporary(p)
                    if self.carries_inner(*p, *at, issue, stop, Calls::Signatures, &mut Seen::default())))))
    }

    fn carries_inner(&self, place: Place<'tcx>, at: Location, issue: Location, stop: Stop<'_>, calls: Calls,
        seen: &mut Seen) -> bool {
        let key = place_key(place);
        // (Cut on a lap: no evidence that it carries the loan.)
        if !seen.done.insert((at, key.clone())) || !seen.walk.enter(at, key) { return false; }
        let provenance = self.value(place, at, stop);
        let carries = provenance.alternatives.iter().any(|t| self.traced_carries(t, issue, stop, calls, seen));
        seen.walk.leave();
        carries
    }

    fn traced_carries(&self, t: &Traced<'tcx>, issue: Location, stop: Stop<'_>, calls: Calls,
        seen: &mut Seen) -> bool {
        t.through.contains(&issue) || match &t.origin {
            Origin::Borrow { at, referent, .. } => *at == issue
                || referent.call().is_some_and(|call| self.call_carries(call, issue, stop, calls, seen))
                || matches!(&**referent, Origin::Temporary(p) if self.carries_inner(*p, *at, issue, stop, calls, seen)),
            Origin::CallResult { call, .. } => self.call_carries(*call, issue, stop, calls, seen),
            // A new aggregate (a tuple, a struct, a closure's captures) carries
            // what its operands carry.
            Origin::New { at: built, what: "aggregate" } =>
                self.operands(*built).into_iter().any(|(_, op)| self.carries_inner(op, *built, issue, stop, calls, seen)),
            _ => false,
        }
    }

    /// A deref or index protocol call returns a reference derived from its
    /// receiver: its result carries what the receiver carries. With
    /// `Calls::Signatures`, so does any call whose signature ties its
    /// result to an argument (`id(&s)`'s parameter, `v.iter()`'s `&self`),
    /// as the borrow checker keeps that argument's loans for the result.
    fn call_carries(&self, call: Location, issue: Location, stop: Stop<'_>, calls: Calls,
        seen: &mut Seen) -> bool {
        let TerminatorKind::Call { func, args, destination, .. } = &self.body.basic_blocks[call.block].terminator().kind else { return false };
        let inputs = match calls {
            Calls::Protocols if matches!(super::draw_model::call_protocol(self.tcx, func), Some("deref" | "index")) => BTreeSet::from([0]),
            Calls::Protocols => return false,
            Calls::Signatures => match super::call_stores::result_ties(self.tcx, self.body, func, args, *destination, &[]) {
                Some(tie) => tie.inputs,
                None => return false,
            },
        };
        inputs.iter().filter_map(|&i| args.get(i)?.node.place()).any(|p| self.carries_inner(p, call, issue, stop, calls, seen))
    }

    /// Where something may write the place a clobbering borrow takes
    /// through that borrow: an indirect store or a call reached by a
    /// reference derived from it, of a type that overlaps the place's
    /// (`rb.push('0')` writes `**rb`, a String, not `*rb`, the reference
    /// `rb` borrows). A raw address can be written anywhere after it is
    /// taken; an unknown source may carry the borrow.
    fn clobber_writes(&self, def: &Def<'tcx>, sites: &[WriteSite<'tcx>],
        overlap: &mut std::collections::HashMap<(rustc_middle::ty::Ty<'tcx>, rustc_middle::ty::Ty<'tcx>, bool), bool>) -> Vec<Location> {
        let target = self.tcx.erase_and_anonymize_regions(def.place.ty(self.body, self.tcx).ty);
        if let Some(StatementKind::Assign(a)) = self.body.basic_blocks[def.at.block].statements.get(def.at.statement_index).map(|s| &s.kind) {
            if matches!(a.1, Rvalue::RawPtr(..)) { return vec![def.at]; }
        }
        let mut out = Vec::new();
        for site in sites {
            if out.last() == Some(&site.at) { continue; }
            if site.reference.is_none_or(|(place, written, through)| {
                *overlap.entry((written, target, through)).or_insert_with(|| overlaps(self.tcx, written, target, through))
                    && self.may_carry(place, site.at, def.at, &mut Seen::default())
            }) { out.push(site.at); }
        }
        out
    }

    /// Everything in the blocks that run that may write through a reference,
    /// in their order. (The same for every borrow: a function has hundreds of
    /// each.)
    fn write_sites(&self) -> Vec<WriteSite<'tcx>> {
        let body = self.body;
        let erased = |place: Place<'tcx>| self.tcx.erase_and_anonymize_regions(place.ty(body, self.tcx).ty);
        let into = |place: Place<'tcx>| {
            let k = reference_deref(self.tcx, body, place)?;
            let base = Place { local: place.local, projection: self.tcx.mk_place_elems(&place.projection[..k]) };
            Some((base, erased(place), false))
        };
        let mut out = Vec::new();
        for &block in &self.runs {
            let data = &body.basic_blocks[block];
            for (statement_index, st) in data.statements.iter().enumerate() {
                let StatementKind::Assign(a) = &st.kind else { continue };
                out.extend(into(a.0).map(|r| WriteSite { at: Location { block, statement_index }, reference: Some(r) }));
            }
            let at = body.terminator_loc(block);
            match &data.terminator().kind {
                TerminatorKind::Call { args, destination, .. } => {
                    let through = args.iter().filter_map(|arg| arg.node.place()).map(|place| (place, erased(place), true));
                    out.extend(into(*destination).into_iter().chain(through).map(|r| WriteSite { at, reference: Some(r) }));
                }
                TerminatorKind::InlineAsm { .. } => out.push(WriteSite { at, reference: None }),
                _ => {}
            }
        }
        out
    }

    /// Whether the value in `place` at `at` may derive from the reference
    /// the borrow at `issue` made (an unknown source may).
    fn may_carry(&self, place: Place<'tcx>, at: Location, issue: Location, seen: &mut Seen) -> bool {
        let key = place_key(place);
        if !seen.done.insert((at, key.clone())) { return false; }
        // (A lap is unknown, and an unknown source may carry the borrow.)
        if !seen.walk.enter(at, key) { return true; }
        let may = self.may_carry_value(place, at, issue, seen);
        seen.walk.leave();
        may
    }

    fn may_carry_value(&self, place: Place<'tcx>, at: Location, issue: Location, seen: &mut Seen) -> bool {
        let provenance = self.value(place, at, Stop::Contents);
        !provenance.unknown.is_empty() || provenance.alternatives.iter().any(|t| t.through.contains(&issue) || match &t.origin {
            Origin::Borrow { at: issued, referent, .. } => *issued == issue || match &**referent {
                Origin::Temporary(p) => self.may_carry(*p, *issued, issue, seen),
                Origin::CallResult { call, .. } => self.call_may_carry(*call, issue, seen),
                _ => false,
            },
            Origin::CallResult { call, .. } => self.call_may_carry(*call, issue, seen),
            Origin::New { at: built, what: "aggregate" } =>
                self.operands(*built).into_iter().any(|(_, op)| self.may_carry(op, *built, issue, seen)),
            _ => false,
        })
    }

    fn call_may_carry(&self, call: Location, issue: Location, seen: &mut Seen) -> bool {
        let TerminatorKind::Call { args, .. } = &self.body.basic_blocks[call.block].terminator().kind else { return true };
        args.iter().filter_map(|a| a.node.place()).any(|p| self.may_carry(p, call, issue, seen))
    }

    pub(crate) fn is_argument(&self, local: Local) -> bool {
        local != rustc_middle::mir::RETURN_PLACE && local.index() <= self.body.arg_count
    }

    pub(crate) fn runs(&self, block: BasicBlock) -> bool {
        self.runs.contains(&block)
    }
}

/// A location that may write through a reference: the place the reference
/// is in, the (erased) type written or passed on, and whether the write is
/// anywhere behind it (an argument). `None`: `asm!`, which may write anything.
struct WriteSite<'tcx> { at: Location, reference: Option<(Place<'tcx>, rustc_middle::ty::Ty<'tcx>, bool)> }

/// Whether a write of a value of type `written` (or, `through_pointer`,
/// anything reachable by writes through a pointer of that type) can change
/// a place of type `place`: one contains the other. A type parameter or an
/// opaque type may be anything.
fn overlaps<'tcx>(tcx: TyCtxt<'tcx>, written: rustc_middle::ty::Ty<'tcx>, place: rustc_middle::ty::Ty<'tcx>, through_pointer: bool) -> bool {
    use rustc_middle::ty::TyKind;
    // (Neither type has a parameter or a name left to resolve, see below.)
    let env = rustc_middle::ty::TypingEnv::fully_monomorphized();
    let contains = |outer, inner, mutable_refs: bool| super::type_parts::find(outer, |part, parts| {
        if part == inner { return Some(true); }
        match *part.kind() {
            TyKind::Param(_) | TyKind::Alias(..) | TyKind::Infer(_) | TyKind::Dynamic(..) | TyKind::Foreign(_) => return Some(true),
            TyKind::RawPtr(..) if mutable_refs => return Some(true),
            // (What a type owns through a raw pointer it declares with this:
            // `Vec<T>` has a `PhantomData<T>` in it, as `Box` and `Rc` do,
            // `IterMut<'a, T>` a `PhantomData<&'a mut T>`.)
            TyKind::Adt(def, args) if def.is_phantom_data() => parts.push(args.type_at(0)),
            TyKind::Adt(def, args) => {
                parts.extend(def.all_fields().map(|f| super::type_parts::field_ty(tcx, env, f, args)));
            }
            TyKind::Tuple(fields) => parts.extend(fields.iter()),
            TyKind::Array(elem, _) | TyKind::Slice(elem) => parts.push(elem),
            TyKind::Closure(_, args) => parts.push(args.as_closure().tupled_upvars_ty()),
            TyKind::Ref(_, pointee, m) if mutable_refs && m.is_mut() => parts.push(pointee),
            _ => {}
        }
        None
    });
    let generic = |ty: rustc_middle::ty::Ty<'tcx>| ty.has_param() || ty.has_aliases();
    if generic(written) || generic(place) { return true; }
    let written = match (*written.kind(), through_pointer) {
        (TyKind::Ref(_, pointee, m), true) if m.is_mut() => pointee,
        (TyKind::RawPtr(..), true) => return true,
        (TyKind::Ref(_, pointee, _), true) if !crate::facts::type_parts::is_freeze(tcx, env, tcx.erase_and_anonymize_regions(pointee)) => pointee,
        // (Nothing is written through a shared reference to frozen data.)
        (TyKind::Ref(..), true) => return false,
        (_, true) => return contains(written, place, true),
        (_, false) => written,
    };
    contains(written, place, through_pointer) || contains(place, written, false)
}

/// Walk single successors from `block` (skipping cleanup), visiting each
/// block once: the chain of blocks a path runs with no choice, until it
/// branches, joins (when `stop_at_join`), returns or loops.
pub(crate) fn single_successor_chain(body: &Body<'_>, mut block: BasicBlock, stop_at_join: bool) -> Vec<BasicBlock> {
    let mut chain = vec![block];
    let mut seen = BTreeSet::from([block]);
    loop {
        let mut next = super::graph::View::CheckedNormal.successors(body, block).into_iter();
        let (Some(b), None) = (next.next(), next.next()) else { return chain };
        if stop_at_join && crate::facts::graph::incoming(body, b).len() != 1 { return chain; }
        if !seen.insert(b) { return chain; }
        chain.push(b);
        block = b;
    }
}
