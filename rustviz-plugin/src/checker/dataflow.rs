//! Rustc's fixed points. The join belongs to the point before an instruction,
//! not the preceding edge. Keep both sides of a join. In particular a call
//! writes its destination only on the successful edge.
use super::*;
use rustc_borrowck::consumers::{Borrows, places_conflict, PlaceConflictBias};
use rustc_mir_dataflow::{Analysis, ResultsCursor, impls::{self, *}, move_paths::*};

use rustc_index::bit_set::MixedBitSet;
use rustc_mir_dataflow::{drop_flag_effects_for_location, on_lookup_result_bits, DropFlagState};

/// The move that can account for an uninitialised path. Its instruction
/// can be on a compiler-only edge and have no point on the drawing graph.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub(crate) struct Taken {
    /// The part whose drop flag changed, and the operand as written.
    /// Rustc can split one operand across many disjoint paths.
    pub place: Slot,
    pub operand: Slot,
    #[serde(serialize_with = "location")] pub at: Location,
    pub row: usize,
}

/// The value of a projection can be absent without ever moving.
/// In particular a variant without that field can reach the join.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Origins {
    moved: MixedBitSet<MoveOutIndex>,
    skipped: MixedBitSet<MovePathIndex>,
}
impl rustc_mir_dataflow::JoinSemiLattice for Origins {
    fn join(&mut self, rhs:&Self) -> bool {
        self.moved.join(&rhs.moved) | self.skipped.join(&rhs.skipped)
    }
}

/// Keep the cause alongside MaybeUninitializedPlaces. Use the same
/// effects and the same predecessors, including imaginary ones. A drop
/// or end of storage can remove a value but is not a move by the user.
struct MoveOrigins<'a, 'tcx> {
    body: &'a Body<'tcx>,
    moves: &'a MoveData<'tcx>,
}

impl rustc_mir_dataflow::fmt::DebugWithContext<MoveOrigins<'_, '_>> for Origins {}

impl MoveOrigins<'_, '_> {
    fn clear(&self, state: &mut Origins, path: MovePathIndex) {
        for &i in &self.moves.path_map[path] { state.moved.remove(i); }
        state.skipped.insert(path);
    }

    fn apply(&self, state: &mut Origins, loc: Location, dead: bool) {
        // Moves of the operands precede the write, even in `x = x`.
        if !dead {
            for &i in &self.moves.loc_map[loc] {
                state.moved.insert(i);
            }
        }
        drop_flag_effects_for_location(self.body, self.moves, loc, |path, effect| {
            if dead || effect == DropFlagState::Present {
                self.clear(state,path);
            } else if !self.moves.loc_map[loc].is_empty() {
                // Rustc reports the whole subtree for a move of its
                // parent. A Drop also sets Absent but has no move.
                state.skipped.remove(path);
            }
        });
    }
}

impl<'tcx> Analysis<'tcx> for MoveOrigins<'_, 'tcx> {
    type Domain = Origins;
    const NAME: &'static str = "move_origins";
    fn bottom_value(&self, _: &Body<'tcx>) -> Origins {
        Origins {moved:MixedBitSet::new_empty(self.moves.moves.len()),
                 skipped:MixedBitSet::new_empty(self.moves.move_paths.len())}
    }
    fn initialize_start_block(&self, _: &Body<'tcx>, state: &mut Origins) {state.skipped.insert_all();}

    fn apply_primary_statement_effect(&self, state: &mut Origins, stmt: &mir::Statement<'tcx>, loc: Location) {
        self.apply(state,loc,matches!(stmt.kind,mir::StatementKind::StorageDead(_)));
    }

    fn apply_primary_terminator_effect<'mir>(&self, state: &mut Origins,
        term: &'mir mir::Terminator<'tcx>, loc: Location) -> mir::TerminatorEdges<'mir, 'tcx> {
        self.apply(state,loc,false);
        term.edges()
    }

    fn apply_call_return_effect(&self, state: &mut Origins, _: mir::BasicBlock, dest: mir::CallReturnPlaces<'_, 'tcx>) {
        dest.for_each(|place| on_lookup_result_bits(self.moves, self.moves.rev_lookup.find(place.as_ref()),
            |path| self.clear(state,path)));
    }
}

type Init = <MaybeInitializedPlaces<'static, 'static> as Analysis<'static>>::Domain;
type Ever = EverInitializedPlacesDomain;
type Missing = MaybeUninitializedPlacesDomain;
type Locals = <MaybeLiveLocals as Analysis<'static>>::Domain;

struct Values {
    has: Init,
    missing: Missing,
    taken: Origins,
    ever: Ever,
    stored: Locals,
}
struct Path {
    exact: bool,
    bit: MovePathIndex,
    parts: Vec<MovePathIndex>,
    inits: Vec<InitIndex>,
}

/// A value and an uninitialised path can both reach one point. A product
/// may still have its top bit set when some field has been moved out.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
pub(crate) struct Value {
    pub stored: bool,
    pub ever: bool,
    pub present: bool,
    pub absent: bool,
    pub partial: bool,
}
impl Value {
    pub fn whole(self) -> bool { self.present && !self.absent && !self.partial }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub(crate) struct InForce {
    pub id: usize,
    pub active: bool,
}

/// Results for a body. Bit sets keep large sparse programs affordable.
pub(crate) struct Flow {
    paths: Vec<Option<Path>>,
    roots: Vec<Local>,
    permanent: BTreeSet<Slot>,
    reasons: Vec<Vec<(MoveOutIndex,Taken)>>,
    before: Vec<Values>,
    joined:BTreeMap<GapId,(Values,Vec<InForce>)>,
    after: BTreeMap<Point, Values>,
    live: Vec<Locals>,
    pub borrows: Vec<Vec<InForce>>,
    pub along: Vec<Vec<InForce>>,
    conflicts: Vec<BTreeSet<Slot>>,
}

impl Flow {
    fn values(&self, g: &Graph, at: At) -> &Values {
        match at {
            At::Before(n) => &self.before[n],
            At::Entering(id,_)=>&self.joined[&id].0,
            At::Along(e) => {
                let edge = g.edges[e];
                self.after.get(&edge.from).unwrap_or(&self.before[edge.to])
            }
        }
    }
    pub fn value(&self, g: &Graph, slot: Slot, at: At) -> Value {
        // The lifetime and initialization of an item do not depend
        // on the StorageLive/Dead of the address used to access it.
        if self.permanent.contains(&slot) {
            return Value { stored:true,ever:true,present:true,absent:false,partial:false };
        }
        let v = self.values(g, at);
        let stored = v.stored.contains(self.roots[slot]);
        let Some(p) = &self.paths[slot] else { return Value { stored, ..Default::default() } };
        let ever = p.inits.iter().any(|&i| v.ever.contains(i));
        let present = v.has.contains(p.bit);
        let absent = v.missing.contains(p.bit);
        let partial = p.exact && present && p.parts.iter().any(|&bit| v.missing.contains(bit));
        Value { stored, ever, present, absent, partial }
    }
    pub fn can_skip_move(&self,g:&Graph,slot:Slot,at:At)->bool {
        self.paths[slot].as_ref().is_some_and(|p|self.values(g,at).taken.skipped.contains(p.bit))
    }
    pub fn moves<'a>(&'a self, g: &Graph, vars: &'a [Variable], slot: Slot, at: At) -> impl Iterator<Item=Taken> + 'a {
        let taken = &self.values(g, at).taken;
        let key = &vars[slot].key;
        self.reasons[self.roots[slot].index()].iter().filter_map(move |&(i,m)| {
            let other = &vars[m.place].key;
            (taken.moved.contains(i) && (key.contains(other) || other.contains(key))).then_some(m)
        })
    }
    pub fn live(&self, slot: Slot, n: Point) -> bool { self.live[n].contains(self.roots[slot]) }
    pub fn loans(&self, at: At) -> &[InForce] {
        match at { At::Before(n) => &self.borrows[n], At::Along(e) => &self.along[e], At::Entering(id,_)=>&self.joined[&id].1 }
    }
    pub fn conflicts(&self, slot: Slot, loan: usize) -> bool {
        self.conflicts[loan].contains(&slot)
    }
}

fn after<'a, 'tcx, A: Analysis<'tcx>>(cursor: &mut ResultsCursor<'a, 'tcx, A>, b: &Body<'tcx>, at: Location) {
    cursor.seek_after_primary_effect(at);
    if let mir::TerminatorEdges::AssignOnReturn { place, return_, .. } = b[at.block].terminator().edges() {
        if !return_.is_empty() {
            cursor.apply_custom_effect(|a, state| a.apply_call_return_effect(state, at.block, place));
        }
    }
}

pub(super) fn analyze<'tcx>(
    tcx: TyCtxt<'tcx>, raw: &'tcx BodyWithBorrowckFacts<'tcx>, g: &Graph,
    p: &Places<'tcx>, loans: &[Borrow], moves: &MoveData<'tcx>,
    path_slots: &[Slot], source: &BodySource, steps: &[Step], detached: &[Detached],
) -> Flow {
    let b = &raw.body;
    let roots = p.raw.iter().map(|q| q.local).collect();
    let paths = p.raw.iter().map(|place| {
        let (bit, exact) = match moves.rev_lookup.find(place.as_ref()) {
            LookupResult::Exact(i) => (i, true),
            LookupResult::Parent(Some(i)) => (i, false),
            LookupResult::Parent(None) => return None,
        };
        let mut parts = Vec::new();
        let mut more = vec![bit];
        while let Some(parent) = more.pop() {
            let mut c = moves.move_paths[parent].first_child;
            while let Some(i) = c {
                parts.push(i);
                more.push(i);
                c = moves.move_paths[i].next_sibling;
            }
        }
        let root = moves.rev_lookup.find_local(place.local).unwrap_or(bit);
        let inits = moves.init_path_map[root].to_vec();
        Some(Path { bit, exact, parts, inits })
    }).collect();

    let off_graph: BTreeMap<_,_> = detached.iter().map(|d| ((d.at.block,d.at.statement_index),d)).collect();
    let mut reasons = vec![vec![]; b.local_decls.len()];
    for (i,m) in moves.moves.iter_enumerated() {
        let at = m.source;
        let (row,step) = match g.id(at) {
            Some(n) => (source.row(n),&steps[n]),
            None => {
                let d=off_graph[&(at.block,at.statement_index)];
                (d.row,&d.step)
            }
        };
        let place = path_slots[m.path.index()];
        let part=p.raw[place];
        // A move path can cover one element of a subslice. Use the
        // original Move at this instruction for the name, keeping the
        // individual bits for queries about what is still present.
        let operand = step.uses.iter().filter(|u|u.op==Operation::Move)
            .find(|u| u.slot==place || places_conflict(tcx,b,part,p.raw[u.slot],PlaceConflictBias::NoOverlap))
            .map_or(place,|u|u.slot);
        reasons[part.local.index()].push((i,Taken { place, operand, at, row }));
    }
    let mut origins = MoveOrigins { body: b, moves }.iterate_to_fixpoint(tcx,b,None).into_results_cursor(b);
    let always = impls::always_storage_live_locals(b);
    let mut stored = MaybeStorageLive::new(std::borrow::Cow::Borrowed(&always)).iterate_to_fixpoint(tcx, b, None).into_results_cursor(b);
    let mut has = MaybeInitializedPlaces::new(tcx, b, moves).iterate_to_fixpoint(tcx, b, None).into_results_cursor(b);
    let mut absent = MaybeUninitializedPlaces::new(tcx, b, moves).iterate_to_fixpoint(tcx, b, None).into_results_cursor(b);
    let mut ever = EverInitializedPlaces::new(b, moves).iterate_to_fixpoint(tcx, b, None).into_results_cursor(b);
    let mut borrows = Borrows::new(tcx, b, &raw.region_inference_context, &raw.borrow_set)
        .iterate_to_fixpoint(tcx, b, None).into_results_cursor(b);
    let mut liveness = MaybeLiveLocals.iterate_to_fixpoint(tcx, b, None).into_results_cursor(b);

    let mut values = |at: Location, post: bool| {
        if post {
            after(&mut has, b, at);
            after(&mut absent, b, at);
            after(&mut ever, b, at);
            after(&mut origins, b, at);
            after(&mut stored, b, at);
        } else {
            has.seek_before_primary_effect(at);
            absent.seek_before_primary_effect(at);
            ever.seek_before_primary_effect(at);
            origins.seek_before_primary_effect(at);
            stored.seek_before_primary_effect(at);
        }
        Values { taken: origins.get().clone(), has: has.get().clone(), missing: absent.get().clone(), ever: ever.get().clone(), stored: stored.get().clone() }
    };
    let mut before = Vec::new();
    let mut exits = BTreeMap::new();
    let mut entering = Vec::new();
    let mut leaving = Vec::new();
    for (n, node) in g.nodes.iter().enumerate() {
        let at = node.at;
        before.push(values(at, false));
        if at == b.terminator_loc(at.block) { exits.insert(n, values(at, true)); }
        borrows.seek_before_primary_effect(at);
        entering.push(borrows.get().iter().map(|i| InForce { id: i.index(), active: loans[i.index()].active(at, b) }).collect::<Vec<_>>());
        borrows.seek_after_primary_effect(at);
        leaving.push(borrows.get().clone());
    }
    // Liveness runs backwards. Read backwards too to avoid replaying a
    // whole block once per statement.
    let mut live: Vec<_> = g.nodes.iter().rev().map(|node| {
        // The analysis runs backwards. Its output at the statement
        // is what is live immediately before it in execution order.
        liveness.seek_after_primary_effect(node.at);
        liveness.get().clone()
    }).collect();
    live.reverse();

    let along = g.edges.iter().map(|e| {
        // Only what the predecessor brought can be in force on this way.
        // An activation at the destination has not happened on the way in.
        entering[e.to].iter().filter_map(|force| {
            let l = &loans[force.id];
            let sent = leaving[e.from].contains(rustc_borrowck::consumers::BorrowIndex::from_usize(l.id));
            sent.then(|| InForce { id: l.id, active: !l.two_phase || l.active(g.at(e.from), b) && l.made != g.at(e.from) })
        }).collect()
    }).collect();
    let mut joined=BTreeMap::new();
    for (id,n,cut) in source.ops.joins(g) {
        use rustc_mir_dataflow::JoinSemiLattice;
        let mut prev=g.nodes[n].before.iter().filter(|w|cut.ways.contains(w))
            .map(|&w|g.at(g.edges[w].from)).chain(cut.analysis.iter().copied());
        let first=prev.next().unwrap();
        let mut value=values(first,true);
        borrows.seek_after_primary_effect(first);
        let mut issued=borrows.get().clone();
        for loc in prev {
            let v=values(loc,true);
            value.has.join(&v.has);
            value.missing.join(&v.missing);
            value.ever.join(&v.ever);
            value.taken.join(&v.taken);
            value.stored.join(&v.stored);
            borrows.seek_after_primary_effect(loc);
            issued.join(borrows.get());
        }
        let force=entering[n].iter().copied().filter(|f|
            issued.contains(rustc_borrowck::consumers::BorrowIndex::from_usize(f.id))).collect();
        joined.insert(id,(value,force));
    }
    let mut family = vec![vec![]; b.local_decls.len()];
    for (s, place) in p.raw.iter().enumerate() { family[place.local.index()].push(s); }
    let conflicts = loans.iter().map(|l| {
        // Untracked MIR reborrows are explicitly outside places_conflict’s
        // domain (it asserts that shared dereferences have no tracked loan).
        if !l.tracked { return BTreeSet::new(); }
        let q = p.raw[l.place];
        // The one shared dereference tracked by BorrowSet is the
        // compiler's reference to a thread-local. Comparing an access to
        // that reference itself with a loan of its pointee is outside
        // places_conflict's domain too. Copying it cannot touch the
        // thread-local. Compare all actual accesses to the pointee.
        let decl = &b.local_decls[q.local];
        let tls = decl.is_ref_to_thread_local() && matches!(decl.ty.kind(), ty::Ref(_, _, mir::Mutability::Not))
            && q.projection.first() == Some(&mir::ProjectionElem::Deref);
        family[q.local.index()].iter().copied().filter(|&s|
            (!tls || !p.raw[s].projection.is_empty()) &&
            places_conflict(tcx, b, q, p.raw[s], PlaceConflictBias::Overlap)
        ).collect()
    }).collect();
    let permanent=p.vars.iter().enumerate().filter_map(|(s,v)|
        (v.static_def.is_some() && v.parent.is_some()).then_some(s)).collect();
    Flow { permanent, reasons, paths, roots, joined, before, after: exits, live, borrows: entering, along, conflicts }
}
