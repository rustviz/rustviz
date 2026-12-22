//! Reference-slot liveness. A reference slot is live at a boundary when it
//! holds a reference (it is initialized) and either rustc's own liveness
//! (`MaybeLiveLocals`) says the slot is read later, or a loan of the slot
//! or of a place under it is still in scope. The loan's kind doesn't
//! matter, and neither does whether the reference itself carries a local
//! loan: a `&'static str` read later is live, and so is a slot something
//! else still borrows. `holds` keeps describing what the reference
//! restricts, not whether it is in use. A field slot's own reads decide
//! for it (`field_read_later`): the local's liveness is its fields'.
use super::schema::{ReferenceType, State};
use rustc_middle::mir::{Body, Local, Location, Place};
use rustc_middle::ty::TyCtxt;
use rustc_borrowck::consumers::{BodyWithBorrowckFacts, Borrows};
use rustc_mir_dataflow::impls::MaybeLiveLocals;
use rustc_mir_dataflow::{Analysis, ResultsCursor};

/// Whether a reference slot is in use. Agreement between snapshots
/// (`agree_cells`, interval merging) compares what a cell restricts and
/// holds, as before liveness was recorded, so this flag doesn't take part
/// in cell equality.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Live(pub bool);

impl PartialEq for Live {
    fn eq(&self, _: &Self) -> bool { true }
}

impl Eq for Live {}

pub(crate) struct Liveness<'mir, 'tcx> {
    tcx: TyCtxt<'tcx>,
    body: &'mir Body<'tcx>,
    live: ResultsCursor<'mir, 'tcx, MaybeLiveLocals>,
    loans: ResultsCursor<'mir, 'tcx, Borrows<'mir, 'tcx>>,
    /// Base local of each loan's borrowed place, by loan index.
    lenders: Vec<Local>,
    /// r57k2: each loan's borrowed place is a whole local (`&r`, `&mut r`,
    /// a closure's capture of `r` itself) and its reference isn't a match
    /// guard's (`RefForGuard`) or a `match`'s fake borrow, by loan index.
    whole: Vec<bool>,
    /// Per field slot, the locations from which `field_read_later`'s walk
    /// reaches a read before a kill: computed once, as every boundary of
    /// the body asks.
    field_readable: std::collections::HashMap<Place<'tcx>, std::collections::BTreeSet<Location>>,
    /// `later_read_arms`: the paths its walks take, interned, shared by
    /// every walk of the body.
    arm_paths: ArmPaths,
    /// `later_read_arms`' result per (local, read, limit): several ends ask
    /// for the same holder's last read.
    later_reads: std::collections::BTreeMap<(Local, Location, usize), Option<Vec<Vec<(crate::facts::draw_model::BranchId, usize)>>>>,
}

/// intR59: `Liveness::later_read_arms`' paths, by the arms each took
/// (the latest arm per branch), interned (path 0 is the empty path), with
/// the arms each block enters (`arms_of`, which walks HIR) and the path
/// entering a block from a path gives, each computed once per body.
#[derive(Default)]
struct ArmPaths {
    /// Each path as (branch, arm) pairs sorted by the branch's number.
    paths: Vec<Vec<(u32, usize)>>,
    /// Looked up only, never iterated: a hash map's order can't reach the output.
    ids: rustc_data_structures::fx::FxHashMap<Vec<(u32, usize)>, usize>,
    block_arms: std::collections::BTreeMap<rustc_middle::mir::BasicBlock, Vec<(crate::facts::draw_model::BranchId, usize)>>,
    /// Looked up only, never iterated.
    next: rustc_data_structures::fx::FxHashMap<(usize, rustc_middle::mir::BasicBlock), usize>,
}

impl ArmPaths {
    fn intern(&mut self, p: Vec<(u32, usize)>) -> usize {
        if let Some(&id) = self.ids.get(&p) { return id; }
        self.paths.push(p.clone());
        self.ids.insert(p, self.paths.len() - 1);
        self.paths.len() - 1
    }

    /// The path after entering block `b` on path `path`: the block's arms
    /// replace the path's arm of the same branch.
    fn enter(&mut self, path: usize, b: rustc_middle::mir::BasicBlock,
        arms_of: &dyn Fn(rustc_middle::mir::BasicBlock) -> Vec<(crate::facts::draw_model::BranchId, usize)>) -> usize {
        if self.paths.is_empty() { self.intern(Vec::new()); }
        if let Some(&id) = self.next.get(&(path, b)) { return id; }
        let mut p = self.paths[path].clone();
        for (branch, index) in self.block_arms.entry(b).or_insert_with(|| arms_of(b)).iter() {
            match p.binary_search_by_key(&branch.0, |&(k, _)| k) {
                Ok(at) => p[at].1 = *index,
                Err(at) => p.insert(at, (branch.0, *index)),
            }
        }
        let id = self.intern(p);
        self.next.insert((path, b), id);
        id
    }

    /// Path `path` as (branch, arm) pairs in the branches' order.
    fn key(&self, path: usize) -> Vec<(crate::facts::draw_model::BranchId, usize)> {
        let mut key: Vec<_> = self.paths[path].iter().map(|&(b, i)| (crate::facts::draw_model::BranchId(b), i)).collect();
        key.sort_by(|a, b| a.0.cmp(&b.0));
        key
    }
}

impl<'mir, 'tcx> Liveness<'mir, 'tcx> {
    pub(crate) fn new(tcx: TyCtxt<'tcx>, body: &'mir Body<'tcx>, bwf: &'mir BodyWithBorrowckFacts<'tcx>) -> Self {
        let borrows = Borrows::new(tcx, body, &bwf.region_inference_context, &bwf.borrow_set);
        Self {
            tcx,
            body,
            live: MaybeLiveLocals.iterate_to_fixpoint(tcx, body, None).into_results_cursor(body),
            loans: borrows.iterate_to_fixpoint(tcx, body, None).into_results_cursor(body),
            lenders: bwf.borrow_set.location_map().values().map(|borrow| borrow.borrowed_place().local).collect(),
            // (Not a match guard's own reference to its binding,
            // `RefForGuard`: only the guard reads through it.)
            whole: bwf.borrow_set.location_map().values().map(|borrow| borrow.borrowed_place().projection.is_empty()
                && !matches!(borrow.kind(), rustc_middle::mir::BorrowKind::Fake(_))
                && !body.local_decls[borrow.assigned_place().local].is_ref_for_guard()).collect(),
            field_readable: Default::default(),
            arm_paths: ArmPaths::default(),
            later_reads: Default::default(),
        }
    }

    /// Per location of `block`, the locals whose value is used past it:
    /// read, moved or dropped later, or lent by a loan still in scope
    /// there. (An end of storage alone uses nothing.)
    pub(crate) fn used_past(&mut self, block: rustc_middle::mir::BasicBlock) -> Vec<(Location, rustc_index::bit_set::DenseBitSet<Local>)> {
        let locals = self.body.local_decls.len();
        // (Backward analysis: before a statement's effect is the state
        // past it, and the walk goes from the block's end.)
        let mut out: Vec<_> = (0..=self.body.terminator_loc(block).statement_index).rev().map(|statement_index| {
            let at = Location { block, statement_index };
            self.live.seek_before_primary_effect(at);
            let mut used = rustc_index::bit_set::DenseBitSet::new_empty(locals);
            for local in self.live.get().iter() { used.insert(local); }
            (at, used)
        }).collect();
        for (at, used) in out.iter_mut().rev() {
            self.loans.seek_after_primary_effect(*at);
            for loan in self.loans.get().iter() {
                if let Some(&local) = self.lenders.get(loan.index()) { used.insert(local); }
            }
        }
        out
    }

    /// A loan of the local or of a place under it (`&slot`, `&*slot`,
    /// `&(*slot).f`) is in scope at the boundary.
    pub(crate) fn lent_under(&mut self, local: Local, exits: &[Location], after: bool, edge_to: Option<Location>) -> bool {
        let lenders = &self.lenders;
        let lent = |cursor: &mut ResultsCursor<'mir, 'tcx, Borrows<'mir, 'tcx>>| cursor.get().iter()
            .any(|loan| lenders.get(loan.index()) == Some(&local));
        if let Some(to) = edge_to {
            self.loans.seek_before_primary_effect(to);
            return lent(&mut self.loans);
        }
        exits.iter().any(|&at| {
            if after { self.loans.seek_after_primary_effect(at) } else { self.loans.seek_before_primary_effect(at) }
            lent(&mut self.loans)
        })
    }

    /// r57k2: a loan of the local itself (`let rd2 = &rd;`, a closure that
    /// captures `r` by reference) is in scope after `read` and, on some
    /// path on from it, still in scope at a location on another row than
    /// `read`'s: what holds that loan can read the local's value through it
    /// later. (A call's own borrow of the local, `println!("{}", q)`'s, is
    /// over within the row.)
    /// Only on the end's own path: a location from which the end (`at`) is
    /// reached, or one its edge (`succ`) leads to; for an end on one edge
    /// of a switch (`edge_only`), only past that edge (before the switch a
    /// loan can be in scope for another edge's sake).
    pub(crate) fn lent_itself_beyond(&mut self, local: Local, read: Location, at: Location, succ: Option<Location>, edge_only: bool,
        row: &dyn Fn(Location) -> usize) -> bool {
        let (lenders, whole) = (&self.lenders, &self.whole);
        self.loans.seek_after_primary_effect(read);
        let mine: std::collections::BTreeSet<_> = self.loans.get().iter()
            .filter(|loan| lenders.get(loan.index()) == Some(&local) && whole.get(loan.index()) == Some(&true)).collect();
        if mine.is_empty() { return false; }
        let body = self.body;
        let next = |l: Location| -> Vec<Location> {
            let data = &body[l.block];
            if l.statement_index < data.statements.len() { vec![l.successor_within_block()] }
            else { crate::facts::graph::View::CheckedNormal.successors(body, l.block).into_iter().map(|b| b.start_location()).collect() }
        };
        let preds = crate::facts::graph::Inputs(body);
        let prev = |l: Location| -> Vec<Location> {
            if l.statement_index > 0 { vec![Location { block: l.block, statement_index: l.statement_index - 1 }] }
            else { preds[l.block].iter().map(|&p| body.terminator_loc(p)).collect() }
        };
        let walk = |from: Vec<Location>, step: &dyn Fn(Location) -> Vec<Location>| {
            let mut seen = std::collections::BTreeSet::new();
            let mut work = from;
            while let Some(l) = work.pop() { if seen.insert(l) { work.extend(step(l)); } }
            seen
        };
        let to_end = if edge_only { Default::default() } else { walk(vec![at], &prev) };
        let after_end = walk(succ.into_iter().collect(), &next);
        let home = row(read);
        let mut seen = std::collections::BTreeSet::new();
        let mut work = next(read);
        while let Some(l) = work.pop() {
            if !seen.insert(l) || !to_end.contains(&l) && !after_end.contains(&l) { continue; }
            self.loans.seek_before_primary_effect(l);
            if !self.loans.get().iter().any(|loan| mine.contains(&loan)) { continue; }
            if row(l) != home { return true; }
            work.extend(next(l));
        }
        false
    }

    /// sp2: the paths on which the local's value is read again after `read`,
    /// each by the source arms it went through (`arms_of` a block it
    /// enters; the latest arm per branch), up to a store of a new value
    /// into the whole local. MIR reads it there: a copy or move of it, a
    /// borrow of it or through it, a write through it, a drop. `let m =
    /// &mut *s; if c { let Some(x) = o else { println!("{}", s); return; };
    /// … }`: s is read again on the path through the `if` and the
    /// let-else's `else`. A drawn leg a path's arms agree with is one on
    /// which `read` isn't the last use. (`None` past `limit` states.)
    pub(crate) fn later_read_arms(&mut self, local: Local, read: Location,
        arms_of: &dyn Fn(rustc_middle::mir::BasicBlock) -> Vec<(crate::facts::draw_model::BranchId, usize)>, limit: usize)
        -> Option<Vec<Vec<(crate::facts::draw_model::BranchId, usize)>>> {
        if let Some(done) = self.later_reads.get(&(local, read, limit)) { return done.clone(); }
        let out = self.later_read_arms_walk(local, read, arms_of, limit);
        self.later_reads.insert((local, read, limit), out.clone());
        out
    }

    fn later_read_arms_walk(&mut self, local: Local, read: Location,
        arms_of: &dyn Fn(rustc_middle::mir::BasicBlock) -> Vec<(crate::facts::draw_model::BranchId, usize)>, limit: usize)
        -> Option<Vec<Vec<(crate::facts::draw_model::BranchId, usize)>>> {
        type B = crate::facts::draw_model::BranchId;
        use rustc_middle::mir::visit::{MutatingUseContext as M, PlaceContext, Visitor};
        struct Access { local: Local, read: bool, killed: bool }
        impl<'tcx> Visitor<'tcx> for Access {
            fn visit_place(&mut self, place: &Place<'tcx>, ctx: PlaceContext, _: Location) {
                if place.local != self.local { return; }
                match ctx {
                    PlaceContext::NonUse(_) => {}
                    PlaceContext::MutatingUse(M::Store | M::Call | M::AsmOutput) if place.projection.is_empty() => self.killed = true,
                    _ => self.read = true,
                }
            }
        }
        use rustc_middle::mir::BasicBlock;
        let body = self.body;
        let ap = &mut self.arm_paths;
        if ap.paths.is_empty() { ap.intern(Vec::new()); }
        // (intR59: the same walk as sp2's, over the same states (location,
        // path), with the same `limit` on how many it visits, so the same
        // result: `None` when more than `limit` states are reachable, else
        // the paths at the reads. sp2's walk had made cr_p27_big render 15
        // -> 22 CPU s, over its 18 s budget. Paths are interned per body
        // (`ArmPaths`); since the walk runs through a block's statements one
        // after another, a block is scanned as a range: to its first
        // statement that reads or overwrites the local (cached per block),
        // or to the first state already visited, whose ranges are kept per
        // (block, path).)
        let access = |l: Location| {
            let mut a = Access { local, read: false, killed: false };
            let data = &body[l.block];
            match data.statements.get(l.statement_index) {
                Some(st) => a.visit_statement(st, l),
                None => a.visit_terminator(data.terminator(), l),
            }
            a
        };
        // The first index at or after `from` (the terminator's is
        // `statements.len()`) where the local is read or overwritten.
        let mut touch_cache: Vec<Option<Option<(usize, bool)>>> = vec![None; body.basic_blocks.len()];
        let mut touch = |bb: BasicBlock, from: usize| -> Option<(usize, bool)> {
            let scan = |from: usize| (from..=body[bb].statements.len()).find_map(|i| {
                let a = access(Location { block: bb, statement_index: i });
                (a.read || a.killed).then_some((i, a.read))
            });
            if from == 0 { *touch_cache[bb.index()].get_or_insert_with(|| scan(0)) } else { scan(from) }
        };
        // The states visited, as ranges of statement indices per (block,
        // path). Every range starts at 0 (a block is entered at its start, and
        // a later entry stops at index 0, already visited), except the
        // first one, after `read` in its block on the empty path (`partial`).
        // (Looked up only, never iterated: a hash map's order can't reach the output.)
        let mut seen: rustc_data_structures::fx::FxHashMap<(BasicBlock, usize), usize> = Default::default();
        let mut partial: Option<(usize, usize)> = None;
        let mut visited = 0usize;
        let mut found: Vec<Vec<(B, usize)>> = Vec::new();
        let mut work: Vec<(Location, usize)> = Vec::new();
        let exits = |ap: &mut ArmPaths, work: &mut Vec<(Location, usize)>, bb: BasicBlock, path: usize| {
            for b in crate::facts::graph::View::CheckedNormal.successors(body, bb).into_iter() {
                work.push((b.start_location(), ap.enter(path, b, arms_of)));
            }
        };
        if read.statement_index < body[read.block].statements.len() { work.push((read.successor_within_block(), 0)); }
        else { exits(ap, &mut work, read.block, 0); }
        while let Some((l, path)) = work.pop() {
            let (bb, from) = (l.block, l.statement_index);
            // The first state of this block and path at or after `from` already visited.
            let whole = seen.get(&(bb, path)).copied();
            let part = partial.filter(|_| bb == read.block && path == 0);
            let stop_seen = [whole.map(|hi| (0, hi)), part].into_iter().flatten()
                .filter(|&(_, hi)| hi >= from).map(|(lo, _)| lo.max(from)).min();
            let stop_touch = touch(bb, from);
            let (last, outcome) = match (stop_seen, stop_touch) {
                (Some(s), Some((t, _))) if s <= t => (s, None),
                (Some(s), None) => (s, None),
                (_, Some((t, read))) => (t + 1, Some(read)),
                (None, None) => (body[bb].statements.len() + 1, Some(false)),
            };
            // States `from..last` are visited now.
            if last > from {
                if from == 0 { seen.insert((bb, path), last - 1); } else { partial = Some((from, last - 1)); }
                visited += last - from;
            }
            if visited > limit { return None; }
            match outcome {
                None => {}
                Some(true) => {
                    let key: Vec<(B, usize)> = ap.key(path);
                    if !found.contains(&key) { found.push(key); }
                }
                Some(false) if stop_touch.is_some() => {}
                Some(false) => exits(ap, &mut work, bb, path),
            }
        }
        Some(found)
    }

    /// The local's current value is read later on some path from the
    /// boundary: after the row's exits (`after`), or before its entries.
    /// A selected outgoing edge is read at its target.
    pub(crate) fn read_later(&mut self, local: Local, exits: &[Location], after: bool, edge_to: Option<Location>) -> bool {
        if let Some(to) = edge_to {
            // Backward analysis: "after the primary effect" is the state
            // on entry to the statement in program order.
            self.live.seek_after_primary_effect(to);
            return self.live.get().contains(local);
        }
        exits.iter().any(|&at| {
            if after { self.live.seek_before_primary_effect(at) } else { self.live.seek_after_primary_effect(at) }
            self.live.get().contains(local)
        })
    }

    /// A field slot's current value is read later on some path from the
    /// boundary (`read_later`'s points): MIR reads the slot, a place under
    /// it, or a place it is part of (the whole struct moved or borrowed)
    /// before anything stores into the slot or a place it is part of, or
    /// ends the local's storage. (Rustc's liveness is per local: a sibling
    /// field's later read keeps the local live, not this field.) A drop is
    /// no read: it uses no reference the slot holds, unless (r57k2 B1) it
    /// drops a value the slot is part of whose type, or the type of a part
    /// between it and the slot, has a destructor (`impl Drop for Guard`
    /// reading `self.0`): that destructor gets the slot's reference, and
    /// the borrow checker counts the drop as a use of it.
    pub(crate) fn field_read_later(&mut self, slot: Place<'tcx>, exits: &[Location], after: bool, edge_to: Option<Location>) -> bool {
        use rustc_middle::mir::visit::{PlaceContext, MutatingUseContext, NonUseContext, Visitor};
        let body = self.body;
        let tcx = self.tcx;
        // (Per prefix length of the slot's projection, the slot excluded:
        // whether the part there has a destructor of its own.)
        let dtor_at: Vec<bool> = (0..slot.projection.len()).map(|k| {
            let ty = Place::ty_from(slot.local, &slot.projection[..k], body, tcx).ty;
            ty.ty_adt_def().is_some_and(|adt| adt.has_dtor(tcx) && !adt.is_manually_drop() && !adt.is_box())
        }).collect();
        // (Projections compared without their types: the slot's and the
        // body's field types can name different region variables.)
        let kinds = |p: &Place<'tcx>| p.projection.iter().map(|e| e.kind()).collect::<Vec<_>>();
        let slot_kinds = kinds(&slot);
        let overlaps = |q: &Place<'tcx>| q.local == slot.local && {
            let (a, b) = (kinds(q), &slot_kinds);
            a.len() <= b.len() && b.starts_with(&a) || b.len() <= a.len() && a.starts_with(b)
        };
        // Per location: whether it reads an overlapping place, and whether
        // it overwrites the slot (a store into the slot or a place it is
        // part of, or the end of the local's storage).
        struct Uses<'a, 'tcx> { overlaps: &'a dyn Fn(&Place<'tcx>) -> bool, slot: Place<'tcx>, dtor_at: &'a [bool], reads: bool, kills: bool }
        impl<'tcx> Visitor<'tcx> for Uses<'_, 'tcx> {
            fn visit_place(&mut self, place: &Place<'tcx>, context: PlaceContext, _: Location) {
                if !(self.overlaps)(place) { return; }
                let covers = place.projection.len() <= self.slot.projection.len();
                match context {
                    PlaceContext::MutatingUse(MutatingUseContext::Store | MutatingUseContext::Call | MutatingUseContext::AsmOutput
                        | MutatingUseContext::SetDiscriminant) if covers => self.kills = true,
                    PlaceContext::MutatingUse(MutatingUseContext::Drop) if covers
                        && self.dtor_at[place.projection.len()..].iter().any(|&d| d) => self.reads = true,
                    PlaceContext::MutatingUse(MutatingUseContext::Drop) | PlaceContext::NonUse(_) => {}
                    _ => self.reads = true,
                }
            }
            fn visit_local(&mut self, local: rustc_middle::mir::Local, context: PlaceContext, _: Location) {
                if local == self.slot.local && matches!(context, PlaceContext::NonUse(NonUseContext::StorageDead)) { self.kills = true; }
            }
        }
        let at = |loc: Location| {
            let mut v = Uses { overlaps: &overlaps, slot, dtor_at: &dtor_at, reads: false, kills: false };
            let data = &body[loc.block];
            if let Some(stmt) = data.statements.get(loc.statement_index) { v.visit_statement(stmt, loc); }
            else { v.visit_terminator(data.terminator(), loc); }
            (v.reads, v.kills)
        };
        let next = |loc: Location| -> Vec<Location> {
            let data = &body[loc.block];
            if loc.statement_index < data.statements.len() { vec![loc.successor_within_block()] }
            else { crate::facts::graph::View::CheckedNormal.successors(body, loc.block).into_iter().map(|b| b.start_location()).collect() }
        };
        // (The locations from which a path reaches a read of the slot
        // before a kill, following `next`: a read, or no kill and a
        // successor in the set. One backward pass per slot.)
        let readable = self.field_readable.entry(slot).or_insert_with(|| {
            let mut uses = std::collections::BTreeMap::new();
            for (block, data) in body.basic_blocks.iter_enumerated() {
                for statement_index in 0..=data.statements.len() {
                    let loc = Location { block, statement_index };
                    uses.insert(loc, at(loc));
                }
            }
            let mut set: std::collections::BTreeSet<Location> = uses.iter().filter(|(_, (reads, _))| *reads).map(|(l, _)| *l).collect();
            let mut work: Vec<Location> = set.iter().copied().collect();
            let preds = crate::facts::graph::Inputs(body);
            while let Some(loc) = work.pop() {
                let before: Vec<Location> = if loc.statement_index > 0 {
                    vec![Location { block: loc.block, statement_index: loc.statement_index - 1 }]
                } else if body.basic_blocks[loc.block].is_cleanup {
                    Vec::new()
                } else {
                    preds[loc.block].iter().map(|&p| body.terminator_loc(p)).collect()
                };
                for p in before {
                    if !uses.get(&p).is_some_and(|(_, kills)| *kills) && set.insert(p) { work.push(p); }
                }
            }
            set
        });
        // (Points to search from: an edge's target, or before or after each
        // of the row's exits.)
        match edge_to {
            Some(to) => readable.contains(&to),
            None => exits.iter().any(|&e| if after { next(e).iter().any(|l| readable.contains(l)) } else { readable.contains(&e) }),
        }
    }

    /// Record the live reference columns of a boundary state. Field slots
    /// share their local's liveness with sibling fields, so they keep the
    /// loans their own origins carry as the sign of use.
    pub(crate) fn mark(&mut self, st: &mut State, slots: &[(Place<'tcx>, &String, ReferenceType)],
        exits: &[Location], after: bool, edge_to: Option<Location>,
    ) {
        for (slot, name, _) in slots {
            if st.locals.get(*name) != Some(&Some(slot.local)) { continue; }
            if !matches!(st.state.get(*name), Some(&crate::facts::table::Init::Own | &crate::facts::table::Init::Partly)) { continue; }
            let read = if slot.projection.is_empty() { self.read_later(slot.local, exits, after, edge_to) }
                else { self.field_read_later(*slot, exits, after, edge_to) };
            if read { st.read_references.insert((*name).clone()); }
            let live = if slot.projection.is_empty() {
                st.holds.get(*name).is_some_and(|loans| !loans.is_empty())
                    || read
                    || self.lent_under(slot.local, exits, after, edge_to)
                    // Rustc records no loan for a reborrow through a shared
                    // reference (`&(*o).0`, `&v[0]` with `v: &Vec`). The
                    // untracked-placeholder pass finds such a reborrow of a
                    // parameter still in scope.
                    || st.caller_reborrow.contains(&slot.local)
                    // A mutable lend of the slot or its current referent
                    // whose loan the in-scope analysis attributes elsewhere.
                    || st.lent_references.contains(*name)
            } else {
                st.holds.get(*name).is_some_and(|loans| !loans.is_empty())
                    || st.field_holds.get(*name).is_some_and(|loans| !loans.is_empty())
                    || st.caller_reborrow.contains(&slot.local) || st.lent_references.contains(*name)
                    // (A field holding a reference no local loan backs, a
                    // `&'static str`: in use where MIR reads it later. The
                    // single model's.)
                    || read
            };
            if live { st.live_references.insert((*name).clone()); }
        }
        for (place, cell) in st.synthetic.iter_mut() {
            if cell.reference_type.is_none() || !cell.init.has_value() { continue; }
            cell.live.0 = !cell.holds.is_empty() || (!cell.lent.is_empty()
                || place.projection.is_empty() && (self.read_later(place.local, exits, after, edge_to)
                    || self.lent_under(place.local, exits, after, edge_to)));
        }
    }
}

/// A fact about a slot's current reference. A reference copied from
/// it, or a loan of the referent, can remain live independently.
#[derive(Clone,Copy,Debug,Eq,PartialEq,Ord,PartialOrd)]
pub(crate) struct ReferenceLimit {
    pub at: Location,
    pub after: Option<Location>,
    pub local: Local,
}

pub(crate) fn reference_limits<'tcx>(tcx:TyCtxt<'tcx>,raw:&BodyWithBorrowckFacts<'tcx>)->Vec<ReferenceLimit>{
    use std::collections::BTreeSet;
    use rustc_middle::mir::{BorrowKind,Rvalue,StatementKind,TerminatorKind,VarDebugInfoContents};
    if !crate::text_oracle::v2::enabled(){return vec![]}
    let (Some(f),Some(table))=(&raw.input_facts,&raw.location_table) else{return vec![]};
    let b=&raw.body;
    let refs=b.var_debug_info.iter().filter_map(|d|{
        let VarDebugInfoContents::Place(p)=d.value else{return None};
        let l=p.as_local()?;
        b.local_decls[l].ty.is_ref().then_some(l)
    }).collect::<BTreeSet<_>>();
    if refs.is_empty(){return vec![]}
    let mut out=BTreeSet::new();
    let mut live=MaybeLiveLocals.iterate_to_fixpoint(tcx,b,None).into_results_cursor(b);
    let run=super::draw_model::running_blocks(tcx,b);
    for &(l,p) in &f.var_used_at{
        if !refs.contains(&l){continue}
        let at=table.to_location(p);
        let block=&b[at.block];
        if block.is_cleanup || !run.contains(&at.block){continue}
        if let Some(s)=block.statements.get(at.statement_index){
            let StatementKind::Assign(a)=&s.kind else{continue};
            if matches!(a.1,Rvalue::Ref(_,BorrowKind::Fake(_),_)){continue}
        }
        live.seek_before_primary_effect(at);
        let replaces=f.var_defined_at.iter().any(|&(x,pt)|x==l && table.to_location(pt)==at);
        if replaces || !live.get().contains(l){out.insert(ReferenceLimit{local:l,at,after:None});}
    }
    for &bb in &run{
        if b[bb].is_cleanup{continue}
        let at=b.terminator_loc(bb);
        // Committing a pattern removes the imaginary borrowck path.
        // Only the real leg is executable. Keep both for liveness.
        if let TerminatorKind::FalseEdge{real_target,imaginary_target}=b[bb].terminator().kind{
            let to=real_target.start_location();
            // Also check a named local whose target is the actual
            // SwitchInt scrutinee. The checker must prove its incoming
            // operand, not just a live imaginary successor.
            let tested=crate::facts::graph::borrow_predecessors(b,bb).iter().filter_map(|&pred|{
                let TerminatorKind::SwitchInt{discr,..}=&b[pred].terminator().kind else{return None};
                let q=discr.place()?;
                (q.is_indirect() && refs.contains(&q.local) && !b.args_iter().any(|x|x==q.local)).then_some(q.local)
            });
            for l in b.args_iter().filter(|l|refs.contains(l)).chain(tested){
                live.seek_after_primary_effect(imaginary_target.start_location());
                if !live.get().contains(l){continue}
                live.seek_after_primary_effect(to);
                if !live.get().contains(l){out.insert(ReferenceLimit{local:l,at,after:Some(to)});}
            }
            continue
        }
        let TerminatorKind::SwitchInt{targets,..}=&b[bb].terminator().kind else{continue};
        live.seek_before_primary_effect(at);
        let before=refs.iter().copied().filter(|&l|live.get().contains(l)).collect::<Vec<_>>();
        for &target in targets.all_targets(){
            if !run.contains(&target){continue}
            let to=target.start_location();
            live.seek_after_primary_effect(to);
            for &l in &before{
                if !live.get().contains(l){out.insert(ReferenceLimit{local:l,at,after:Some(to)});}
            }
        }
    }
    out.into_iter().collect()
}
