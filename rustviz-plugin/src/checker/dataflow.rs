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

/// Already needed when choosing headings. Retain the same compiler
/// result for the later queries about states on individual edges.
pub(super) type Stored<'tcx> = ResultsCursor<'tcx,'tcx,MaybeStorageLive<'tcx>>;

pub(super) fn storage<'tcx>(tcx:TyCtxt<'tcx>, b:&'tcx Body<'tcx>) -> Stored<'tcx> {
    let always=impls::always_storage_live_locals(b);
    MaybeStorageLive::new(std::borrow::Cow::Owned(always)).iterate_to_fixpoint(tcx,b,None).into_results_cursor(b)
}

/// The storage at a visible point must identify at most one local.
/// Include checked predecessors at joins. A shared panic cleanup can
/// receive either live local but has no column on the page.
pub(super) fn apart<'tcx>(b:&'tcx Body<'tcx>, stored:&mut Stored<'tcx>, group:&[Slot])->bool {
    for (block,bb) in mir::traversal::preorder(b) {
        if bb.is_cleanup {continue;}
        for statement_index in 0..=bb.statements.len() {
            stored.seek_before_primary_effect(Location{block,statement_index});
            if group.iter().filter(|&&s|stored.get().contains(Local::from_usize(s))).nth(1).is_some() {return false;}
        }
    }
    true
}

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
    after: BTreeMap<usize, Output>,
    live: Vec<Locals>,
    pub borrows: Vec<Vec<InForce>>,
    pub along: Vec<Vec<InForce>>,
    conflicts: Vec<BTreeSet<Slot>>,
}

/// The borrow checker's edge value, including predecessor blocks
/// which an imaginary pattern edge can reach.
struct Output {
    values: Values,
    point:Option<Point>,
    block:usize,
    loans:Vec<usize>,
}

impl Flow {
    fn values(&self, g: &Graph, at: At) -> &Values {
        match at {
            At::Before(n) => &self.before[n],
            At::Entering(id,_)=>&self.joined[&id].0,
            At::Along(e) => {
                let edge = g.edges[e];
                if g.at(edge.to).statement_index==0 {
                    &self.after[&g.at(edge.from).block.index()].values
                } else {&self.before[edge.to]}
            }
        }
    }
    /// Initialization at this program point, including every path
    /// rustc considered when checking the body. Neither constant
    /// folding nor later drop elaboration establishes certainty.
    pub fn certainty(&self, g: &Graph, slot: Slot, at: At) -> Value {
        // The lifetime and initialization of an item do not depend
        // on the StorageLive/Dead of the address used to access it.
        if self.permanent.contains(&slot) {
            return Value { stored:true,ever:true,present:true,absent:false,partial:false };
        }
        self.status(slot,self.values(g,at))
    }
    fn status(&self,slot:Slot,v:&Values)->Value {
        let stored = v.stored.contains(self.roots[slot]);
        let Some(p) = &self.paths[slot] else { return Value { stored, ..Default::default() } };
        let ever = p.inits.iter().any(|&i| v.ever.contains(i));
        let present = v.has.contains(p.bit);
        let absent = v.missing.contains(p.bit);
        let partial = p.exact && present && p.parts.iter().any(|&bit| v.missing.contains(bit));
        Value { stored, ever, present, absent, partial }
    }
    /// For checking joins, expose the missing bits even on an
    /// input where the entire place is absent. Partial availability
    /// is computed *after* the union of those bits.
    pub fn missing_parts(&self,g:&Graph,slot:Slot,at:At)->Vec<usize> {
        let mut out=vec![];
        if let Some(p)=self.paths[slot].as_ref().filter(|p|p.exact && !self.permanent.contains(&slot)) {
            let m=&self.values(g,at).missing;
            out.extend(p.parts.iter().filter(|&&i|m.contains(i)).map(|i|i.index()));
        }
        out
    }

    /// Some strict subplace was moved on every way to this
    /// point. There can be a drop of a sibling, but no whole
    /// value of this place to hand to its drop glue.
    pub fn incomplete(&self,g:&Graph,s:Slot,at:At)->bool {
        let v=self.values(g,at);
        self.paths[s].as_ref().is_some_and(|p|p.exact && p.parts.iter().any(|&i|
            !v.has.contains(i) && v.missing.contains(i) && !v.taken.skipped.contains(i)))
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
    /// MaybeLiveLocals describes a local including its cleanup.
    /// Table::live also accounts for which lifetimes that needs.
    pub fn local_live(&self, slot: Slot, n: Point) -> bool { self.live[n].contains(self.roots[slot]) }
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
    p: &mut Places<'tcx>, loans: &[Borrow], moves: &MoveData<'tcx>,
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
            after(&mut p.stored, b, at);
        } else {
            has.seek_before_primary_effect(at);
            absent.seek_before_primary_effect(at);
            ever.seek_before_primary_effect(at);
            origins.seek_before_primary_effect(at);
            p.stored.seek_before_primary_effect(at);
        }
        Values { taken: origins.get().clone(), has: has.get().clone(), missing: absent.get().clone(), ever: ever.get().clone(), stored: p.stored.get().clone() }
    };
    let mut before = Vec::new();
    let mut exits = BTreeMap::new();
    let mut entering = Vec::new();
    let mut leaving = Vec::new();
    for node in &g.nodes {
        let at = node.at;
        before.push(values(at, false));
        borrows.seek_before_primary_effect(at);
        entering.push(borrows.get().iter().map(|i| InForce { id: i.index(), active: loans[i.index()].active(at, b) }).collect::<Vec<_>>());
        borrows.seek_after_primary_effect(at);
        leaving.push(borrows.get().clone());
    }
    for (bb,_) in b.basic_blocks.iter_enumerated() {
        if bb!=mir::START_BLOCK && source.forks.incoming[bb.index()].is_empty() {continue;}
        let loc=b.terminator_loc(bb);
        let point=g.id(loc);
        let loans=if let Some(n)=point {leaving[n].iter().map(|id|id.index()).collect()}
            else {
                borrows.seek_after_primary_effect(loc);
                borrows.get().iter().map(|id|id.index()).collect()
            };
        exits.insert(bb.index(),Output {values:values(loc,true),point,block:bb.index(),loans});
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

/// A selected input or an earlier edge of the same path.
#[derive(Clone,Copy)]
pub(super) enum Sample {
    Input(At),
    Edge(usize,usize),
}

/// Borrow checker's states can include imaginary edges. An event
/// in the drawing needs two normal paths to its operation.
#[derive(Clone,Copy,PartialEq,Eq)]
enum Paths { Checked, Normal }

impl Table {
    fn witness(&self,inputs:&[At],test:impl Fn(&Values,Option<&Output>)->(bool,bool))->Option<rustviz_words::Fork> {
        self.on_paths(inputs,Paths::Checked,test)
    }
    fn on_paths(&self,inputs:&[At],paths:Paths,test:impl Fn(&Values,Option<&Output>)->(bool,bool))->Option<rustviz_words::Fork> {
        self.fork_between(inputs,paths,|sample|match sample {
            Sample::Input(at)=>test(self.flow.values(&self.graph,at),None),
            Sample::Edge(bb,_)=>{
                let out=&self.flow.after[&bb];
                test(&out.values,Some(out))
            }
        })
    }

    /// At a mixed input, follow only the still mixed predecessors.
    /// A pair of opposite, single-valued inputs is the evidence for
    /// uncertainty here. Keep the path from each input to this exact
    /// point. A cut can select just a subset of the incoming ways.
    pub(super) fn witness_by(&self,inputs:&[At],test:impl FnMut(Sample)->(bool,bool))->Option<rustviz_words::Fork> {
        self.fork_between(inputs,Paths::Checked,test)
    }

    fn fork_between(&self,inputs:&[At],paths:Paths,mut test:impl FnMut(Sample)->(bool,bool))->Option<rustviz_words::Fork> {
        let flow=&self.flow;
        let g=&self.graph;
        let forks=&self.source.forks;
        let mut ends=[None,None];
        let mut links=Vec::<(usize,Option<usize>)>::new();
        let mut queue=std::collections::VecDeque::new();
        let mut visited=BTreeSet::new();
        let mut enter=|bb:usize,tail:Option<usize>,answer:(bool,bool),links:&mut Vec<_>,queue:&mut std::collections::VecDeque<_>,ends:&mut [Option<usize>;2]| {
            let id=links.len();
            links.push((bb,tail));
            match answer {
                (true,false)=>{ends[0].get_or_insert(id);}
                (false,true)=>{ends[1].get_or_insert(id);}
                (true,true) if visited.insert(bb)=>queue.push_back(id),
                _=>{}
            }
        };
        for &at in inputs {
            let n=g.point(at);
            let bb=g.at(n).block.index();
            if let At::Entering(id,_)=at {
                let cut=&self.source.ops.cuts[id.0];
                let prev=cut.ways.iter().map(|&w|g.at(g.edges[w].from)).chain(cut.analysis.iter().copied().filter(|_|paths==Paths::Checked));
                let last=links.len();
                links.push((bb,None));
                for loc in prev {
                    let i=loc.block.index();
                    if flow.after.contains_key(&i) {
                        enter(i,Some(last),test(Sample::Edge(i,bb)),&mut links,&mut queue,&mut ends);
                    }
                }
            } else {
                let start=if let At::Along(e)=at {g.at(g.edges[e].from).block.index()} else {bb};
                let next=(start!=bb).then(||{links.push((bb,None));links.len()-1});
                enter(start,next,test(Sample::Input(at)),&mut links,&mut queue,&mut ends);
            }
        }
        while let Some(i)=queue.pop_front() {
            if ends.iter().all(Option::is_some) {break;}
            budget::Work::Graph.charge(1);
            let block=links[i].0;
            let add=|prev| {
                let answer=test(Sample::Edge(prev,block));
                enter(prev,Some(i),answer,&mut links,&mut queue,&mut ends);
            };
            match paths {
                Paths::Checked=>forks.incoming[block].iter().copied().for_each(add),
                Paths::Normal=>g.previous_blocks(block).for_each(add),
            }
        }
        let trace=|mut end:Option<usize>| {
            let mut path=vec![];
            while let Some(id)=end {
                let (block,tail)=links[id];
                path.push(block);
                end=tail;
            }
            path
        };
        let [left,right]=ends.map(trace);
        match paths {
            Paths::Checked=>forks.checked(&left,&right),
            Paths::Normal=>forks.normal(g,&left,&right),
        }
    }

    pub fn value_choice(&self,s:Slot,inputs:&[At])->Option<rustviz_words::Fork> {
        let path=self.flow.paths[s].as_ref()?;
        std::iter::once(path.bit).chain(path.parts.iter().copied()).find_map(|i|
            self.witness(inputs,|v,_|(v.has.contains(i),v.missing.contains(i))))
            .or_else(||{
                // A variant's contents are absent both after moving
                // them and on an arm selecting a different variant.
                // A move origin distinguishes these two outcomes.
                let moves=inputs.iter().flat_map(|&at|self.flow.moves(&self.graph,&self.vars,s,at)).collect::<Vec<_>>();
                self.move_choice(s,inputs,&moves)
            })
    }

    pub fn move_choice(&self,s:Slot,inputs:&[At],moves:&[Taken])->Option<rustviz_words::Fork> {
        moves.iter().find_map(|m| {
            let part=if self.vars[s].key.contains(&self.vars[m.place].key) {m.place} else {s};
            let path=self.flow.paths[part].as_ref()?;
            let root=self.flow.roots[part].index();
            let moved=|v:&Values|self.flow.reasons[root].iter().any(|&(id,cause)|cause.place==m.place && v.taken.moved.contains(id));
            self.witness(inputs,|v,_|(moved(v),v.taken.skipped.contains(path.bit)))
        })
    }

    /// Show uncertainty only with two actual paths to the same holder.
    /// BorrowSet bits cannot distinguish an untracked shared origin.
    pub(super) fn shared_choice(&self,at:At,by:Slot,lender:Slot)->Option<rustviz_words::Fork> {
        let key=&self.vars[by].key;
        let choose=|at,key:&PlaceId|self.witness(&[at],|_,out| {
            let Some(out)=out else {return (true,true)};
            let Some(n)=out.point else {return (false,false)};
            let history=self.reaching.after(n);
            let present=history.contents(key).any(|r|r.current && r.invalidated.is_none() &&
                self.borrows[r.loan].shared_lender(&self.vars)==Some(lender));
            (present,!history.required(key,lender))
        });
        choose(at,key).or_else(|| {
            let (n,src)=self.reaching.get(&self.graph,at).prior(key,lender)?;
            choose(At::Before(n),src)
        })
    }

    pub fn loan_choice(&self,at:At,id:usize)->Option<rustviz_words::Fork> {
        self.loan_fork(at,&[id],Paths::Checked)
    }

    pub(super) fn issue_choice(&self,n:Point,ids:&[usize])->Option<rustviz_words::Fork> {
        self.loan_fork(At::Before(n),ids,Paths::Normal)
    }

    fn loan_fork(&self,at:At,ids:&[usize],paths:Paths)->Option<rustviz_words::Fork> {
        self.on_paths(&[at],paths,|_,out| {
            let Some(out)=out else {return (true,true);};
            let active=ids.iter().any(|id|out.loans.contains(id));
            // The issuing instruction is conclusive on an imaginary
            // pattern arm too, even if that arm has no drawing nodes.
            let certain=ids.iter().any(|&id|out.loans.contains(&id) &&
                (out.block==self.borrows[id].made.block.index() ||
                    out.point.is_some_and(|n|self.limits.certain[n].contains(id))));
            (active,!active || !certain)
        })
    }
}

impl Flow {
    /// Count surviving parts together, keeping the correlation between
    /// move paths. A block fixes a flag or leaves it alone. At a mixed
    /// input only the flags still in doubt need predecessors. In particular
    /// a write in this block must not be undone while resolving a sibling.
    pub(super) fn part_counts(&self,g:&Graph,source:&BodySource,slots:&[Slot],inputs:&[At])->Option<BTreeSet<usize>> {
        let mut todo=vec![];
        for &at in inputs {
            let n=match at {At::Before(n)=>n,At::Along(e)=>g.edges[e].from,At::Entering(..)=>return None};
            todo.push((g.at(n).block.index(),self.values(g,at),slots.to_vec(),0));
        }
        let mut counts=BTreeSet::new();
        let mut visited=BTreeSet::new();
        while let Some((bb,v,check,mut present))=todo.pop() {
            budget::Work::Graph.charge(check.len());
            let mut mixed=vec![];
            for slot in check {
                let r=self.status(slot,v);
                if r.partial {return None}
                match (r.present,r.absent) {
                    (true,false)=>present+=1,
                    (false,true)=>{}
                    (true,true)=>mixed.push(slot),
                    _=>return None,
                }
            }
            if mixed.is_empty() {counts.insert(present);}
            else if visited.insert((bb,mixed.clone(),present)) {
                let inputs=&source.forks.incoming[bb];
                if inputs.is_empty() {return None}
                for &prev in inputs {
                    todo.push((prev,&self.after[&prev].values,mixed.clone(),present));
                }
            }
        }
        (!counts.is_empty()).then_some(counts)
    }
}
