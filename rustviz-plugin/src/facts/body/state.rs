//! Stage 7 of `body_facts`: per-row state evaluation (`prepare_state_eval` + `StateEval`)
//! split into column/synthetic evaluation, live-loan scanning, Polonius holder resolution,
//! and final cell enrichment + reference liveness.

use crate::facts::availability::EmptyCause;
use super::*;
use super::events::EventsData;
use super::holder_ends::DropCtx;
use super::holders::HoldersData;
use super::loans::LoansData;
use super::polonius::PoloniusData;
use super::setup::{BodyEnv, CallAndLenderFlags, ColumnsData, FlowCursors};

/// Immutable lookup indexes computed once before evaluating states at rows, arms, joins,
/// loops, and segment points.
pub(super) struct StateLookups<'a, 'tcx> {
    pub(super) first_line: usize,
    pub(super) last_line: usize,
    pub(super) issued: BTreeMap<Location, usize>,
    pub(super) option_places: Vec<(Place<'tcx>, &'a String, bool, Option<Origin>)>,
    pub(super) option_columns: BTreeSet<&'a str>,
    pub(super) uniform_option_refs: BTreeMap<String, bool>,
    pub(super) option_borrows: Vec<(usize, Location, Local, &'a String, Origin)>,
    pub(super) option_refs: Vec<(Local, Origin, Origin)>,
    pub(super) option_fields: Vec<(Local, &'a String, Origin)>,
    pub(super) take_calls: BTreeSet<Location>,
    pub(super) manually_taken: Vec<ManuallyTaken>,
    pub(super) drop_holders_at_reassign: Vec<(Local, &'a String, Vec<Origin>, BTreeSet<usize>)>,
    pub(super) iterator_paths: Vec<(Local, MovePathIndex)>,
    pub(super) item_moves: BTreeMap<(Local, Location), Location>,
    pub(super) iterator_move_edges: Vec<(Local, Location, Location)>,
    pub(super) unchanged_arguments: BTreeSet<Local>,
    pub(super) caller_reborrows: Vec<(Local, usize, Vec<usize>)>,
    pub(super) entries: BTreeMap<usize, BTreeSet<Location>>,
    pub(super) forward_edges: BTreeMap<usize, Vec<(Location, Location, usize)>>,
    pub(super) scoped_entries: BTreeMap<usize, BTreeMap<(Local, String), Vec<Location>>>,
    pub(super) reference_writes: Vec<(Location, Option<BasicBlock>, Place<'tcx>)>,
    pub(super) reborrow_slots: BTreeMap<Location, Place<'tcx>>,
    pub(super) address_taken: Vec<Place<'tcx>>,
    pub(super) direct_slots: BTreeMap<(Local, &'a str), Place<'tcx>>,
    pub(super) returned_arguments: rustc_data_structures::fx::FxHashMap<rustc_hir::def_id::DefId, Option<usize>>,
    pub(super) synthetic_lenders: BTreeMap<usize, Vec<PlaceId>>,
}

/// Mutable memoization caches and reference-liveness cursor used during `state_at`.
pub(super) struct StateCaches<'bwf, 'tcx> {
    ways: Option<Ways<'tcx>>,
    /// Per place, for each location (`Ways::node`): whether some way from it
    /// assigns the place, ends without doing so, and unwinds before it.
    summaries: rustc_data_structures::fx::FxHashMap<Place<'tcx>, Vec<(bool, bool, bool)>>,
    pub(super) liveness: crate::facts::liveness::Liveness<'bwf, 'tcx>,
    value_types: rustc_data_structures::fx::FxHashMap<rustc_middle::ty::Ty<'tcx>, crate::facts::semantics::ValueType>,
    /// The state asked for last.
    pub(super) last: State,
}

/// What the running code's ways are, whatever place is asked about.
struct Ways<'tcx> {
    /// The number of each block's first location.
    first: Vec<usize>,
    /// Where each block's end goes on.
    next: Vec<Vec<BasicBlock>>,
    /// What the cleanup drops when a block's end unwinds, if it can.
    cleanup: Vec<Vec<Place<'tcx>>>,
    /// Every block, behind those it goes on to unless a loop goes back.
    order: Vec<BasicBlock>,
}
impl<'tcx> Ways<'tcx> {
    fn new(env: &BodyEnv<'_, '_, 'tcx>, lookups: &StateLookups<'_, 'tcx>) -> Self {
        let (tcx, body, blocks) = (env.tcx, env.body, &env.rt_body.basic_blocks);
        let first = blocks.iter().scan(0, |n, data| { let first = *n; *n += data.statements.len() + 1; Some(first) }).collect();
        let next = blocks.indices().map(|b| lookups.runtime_successors(env, env.rt_body.terminator_loc(b)).into_iter().map(|l| l.block).collect()).collect();
        let cleanup = blocks.iter().map(|data| {
            let term = data.terminator();
            let can_unwind = match &term.kind {
                TerminatorKind::Call { func, .. } => {
                    let ty = func.ty(&body.local_decls, tcx);
                    rustc_middle::ty::layout::fn_can_unwind(tcx, func.const_fn_def().map(|(def, _)| def), ty.fn_sig(tcx).abi())
                }
                _ => true,
            };
            let mut drops = Vec::new();
            if let (true, Some(&UnwindAction::Cleanup(start))) = (tcx.sess.panic_strategy().unwinds() && can_unwind, term.unwind()) {
                let mut seen = BTreeSet::new();
                let mut at = start;
                while seen.insert(at) && blocks[at].is_cleanup {
                    match blocks[at].terminator().kind {
                        TerminatorKind::Drop { place, target, .. } => {
                            drops.push(place);
                            at = target;
                        }
                        TerminatorKind::Goto { target } => at = target,
                        _ => break,
                    }
                }
            }
            drops
        }).collect();
        let mut order: Vec<BasicBlock> = blocks.reverse_postorder().iter().rev().copied().collect();
        let there: BTreeSet<_> = order.iter().copied().collect();
        order.extend(blocks.indices().filter(|b| !there.contains(b)));
        Ways { first, next, cleanup, order }
    }

    fn node(&self, at: Location) -> usize { self.first[at.block.index()] + at.statement_index }

    /// `StateCaches::summaries` of one place: the least fixpoint, block by
    /// block from the end.
    fn summary(&self, rt_body: &Body<'tcx>, place: Place<'tcx>) -> Vec<(bool, bool, bool)> {
        let writes = |dest: Place<'tcx>| dest.local == place.local && place.projection.starts_with(dest.projection);
        let blocks = &rt_body.basic_blocks;
        let mut out = vec![(false, false, false); blocks.iter().map(|data| data.statements.len() + 1).sum()];
        let (mut round, mut again) = (0, true);
        while std::mem::take(&mut again) {
            round += 1;
            crate::work::work(crate::work::Work::Ahead, out.len());
            for &block in &self.order {
                let data = &blocks[block];
                let first = self.first[block.index()];
                // Unwinding the old value's own destructor still means
                // it was dropped at the overwrite, if there is one.
                let own = matches!(data.terminator().kind, TerminatorKind::Drop { place: dest, .. } if writes(dest));
                let unwinds = !own && self.cleanup[block.index()].iter().any(|dest| writes(*dest));
                let next = &self.next[block.index()];
                let mut flags = if matches!(data.terminator().kind, TerminatorKind::Call { destination, target: Some(_), .. } if writes(destination)) { (true, false, unwinds) }
                    // A diverging call (including panic) has no normal successor.
                    else if next.is_empty() { (false, true, unwinds) }
                    else { next.iter().map(|n| out[self.first[n.index()]]).fold((false, false, unwinds), |f, n| (f.0 | n.0, f.1 | n.1, f.2 | n.2)) };
                let (end, before) = (first + data.statements.len(), out[first]);
                if round > 1 && out[end] == flags { continue; }
                out[end] = flags;
                for (i, st) in data.statements.iter().enumerate().rev() {
                    match &st.kind {
                        StatementKind::Assign(a) if writes(a.0) => flags = (true, false, false),
                        StatementKind::StorageDead(v) if *v == place.local => flags = (false, true, false),
                        _ => {}
                    }
                    out[first + i] = flags;
                }
                again |= out[first] != before;
            }
        }
        out
    }
}

/// Working state passed between the four sub-stages of `StateEval::state_at`.
struct StateWork {
    st: State,
    active: BTreeMap<Local, bool>,
    edge_to: Option<Location>,
    rt_exits: Vec<Location>,
    boundaries: Vec<(Location, bool)>,
    live: BTreeMap<usize, BTreeSet<(Location, bool)>>,
}

/// Evaluator bundling all immutable stage outputs and mutable cursors/caches needed
/// to compute `State` snapshots at arbitrary CFG boundaries.
pub(super) struct StateEval<'e, 'a, 'bwf, 'tcx> {
    pub(super) env: &'e BodyEnv<'a, 'bwf, 'tcx>,
    pub(super) flags: &'e CallAndLenderFlags,
    pub(super) cols: &'e ColumnsData<'tcx>,
    pub(super) pol_data: &'e PoloniusData<'tcx>,
    pub(super) loans_data: &'e LoansData<'a, 'tcx>,
    pub(super) source_slots: &'e crate::facts::holder_path::HolderPath<'a, 'tcx>,
    pub(super) stores: &'e crate::facts::repoints::IncomingStores<'a, 'tcx>,
    pub(super) direct: &'e DirectHolders<'a, 'tcx>,
    pub(super) holders_data: &'e HoldersData<'tcx>,
    pub(super) drop_ctx: &'e DropCtx<'a, 'bwf, 'tcx>,
    pub(super) events_data: &'e EventsData<'tcx>,
    pub(super) lookups: &'e StateLookups<'a, 'tcx>,
    pub(super) cursors: &'e mut FlowCursors<'a, 'bwf, 'tcx>,
    pub(super) caches: &'e mut StateCaches<'bwf, 'tcx>,
}

impl<'a, 'tcx> StateLookups<'a, 'tcx> {
    /// Returns whether `place` is an `Option<&T>` / `Option<&mut T>` and whether its inner ref is Copy.
    fn option_copy(&self, place: Place<'tcx>) -> Option<bool> {
        self.option_places.iter().find(|(p, _, _, _)| *p == place).map(|(_, _, copy, _)| *copy)
    }

    /// Checks whether a backward CFG walk from `locations` can reach entry without crossing any loan in `ids`.
    pub(super) fn may_skip(
        &self,
        env: &BodyEnv<'_, '_, 'tcx>,
        locations: &[Location],
        after: bool,
        ids: &BTreeSet<usize>,
        imaginary: bool,
        mut released: impl FnMut(Location, bool) -> bool,
    ) -> bool {
        let body = env.body;
        let issued = &self.issued;
        let can_walk_back = |loc: Location, imaginary: bool| env.can_walk_back(loc, imaginary);
        let predecessors = |loc: Location| env.predecessors(loc);
    let mut work: Vec<_> = locations.iter().map(|l| (*l, after)).collect();
    let mut seen = BTreeSet::new();
    while let Some((loc, inclusive)) = work.pop() {
        if !can_walk_back(loc, imaginary) || !seen.insert((loc, inclusive)) {
            continue;
        }
        if inclusive && issued.get(&loc).is_some_and(|id| ids.contains(id)) {
            continue;
        }
        if released(loc, inclusive) {
            return true;
        }
        if loc.statement_index > 0 {
            work.push((Location { statement_index: loc.statement_index - 1, ..loc }, true));
        } else if loc.block == rustc_middle::mir::START_BLOCK {
            return true;
        } else {
            work.extend(predecessors(loc).iter().map(|&bb| (body.terminator_loc(bb), true)));
        }
    }
    false

    }

    /// Runtime successors of `loc` on `rt_body`.
    fn runtime_successors(&self, env: &BodyEnv<'_, '_, 'tcx>, loc: Location) -> Vec<Location> {
        let rt_body = env.rt_body;
        let rt_rows = Rows { body: rt_body, tcx: env.tcx };
        let executes = env.executes;
        let succs = rt_rows.real_succs(loc);
        if loc.statement_index < rt_body.basic_blocks[loc.block].statements.len() { return succs; }
        succs.into_iter().filter(|s| executes.contains(&s.block)).collect::<Vec<_>>()
    }

    /// Whether reference slot `slot` has been overwritten since `issue` along any path to `exits`.
    fn replaced_since(
        &self,
        env: &BodyEnv<'_, '_, 'tcx>,
        slot: Place<'tcx>,
        issue: Location,
        exits: &[Location],
        after: bool,
        imaginary: bool,
        successor: Option<BasicBlock>,
    ) -> (bool, bool) {
        let body = env.body;
        let reference_writes = &self.reference_writes;
        let can_walk_back = |loc: Location, imaginary: bool| env.can_walk_back(loc, imaginary);
        let predecessors = |loc: Location| env.predecessors(loc);
    let writes: BTreeSet<_> = reference_writes.iter().filter_map(|&(at, target, dest)|
        (at != issue && place_under(slot, dest)).then_some((at, target))).collect();
    if writes.is_empty() { return (false, false); }
    let mut seen = BTreeSet::new();
    let mut work: Vec<_> = exits.iter().map(|&at| (at, after, successor, false)).collect();
    let (mut original, mut replaced) = (false, false);
    while let Some((at, inclusive, target, wrote)) = work.pop() {
        if !seen.insert((at, inclusive, target, wrote)) || !can_walk_back(at, imaginary) { continue; }
        if at == issue && inclusive {
            original |= !wrote;
            replaced |= wrote;
            if original && replaced { break; }
            continue;
        }
        let wrote = wrote || (inclusive && writes.contains(&(at, target)));
        if at.statement_index != 0 {
            work.push((Location { statement_index: at.statement_index - 1, ..at }, true, None, wrote));
        } else {
            work.extend(predecessors(at).iter().map(|&bb| (body.terminator_loc(bb), true, Some(at.block), wrote)));
        }
    }
    (original, replaced)

    }
}

impl<'bwf, 'tcx> StateCaches<'bwf, 'tcx> {
    /// Computes `(always_assigned, unwind)` on forward paths from `exits` for `place`
    /// using per-place memoized least fixpoint over `rt_body`.
    fn next_assignment(
        &mut self,
        env: &BodyEnv<'_, 'bwf, 'tcx>,
        lookups: &StateLookups<'_, 'tcx>,
        place: Place<'tcx>,
        exits: &[Location],
        after: bool,
    ) -> Option<(bool, bool)> {
        let ways = &*self.ways.get_or_insert_with(|| Ways::new(env, lookups));
        let summary = self.summaries.entry(place).or_insert_with(|| ways.summary(env.rt_body, place));
        let starts: Vec<Location> = if after {
            exits.iter().flat_map(|l| lookups.runtime_successors(env, *l)).collect()
        } else { exits.to_vec() };
        let (mut assigned, mut ended, mut unwind) = (false, false, false);
        for s in &starts {
            let f = summary[ways.node(*s)];
            assigned |= f.0; ended |= f.1; unwind |= f.2;
        }
        assigned.then_some((!ended, unwind))
    }
}

/// Stage 7a: prepares all lookup indexes (`StateLookups`) and memoization caches
/// (`StateCaches`) needed for `state_at` snapshots across rows, arms, loops, and joins.
#[allow(clippy::too_many_arguments)]
pub(super) fn prepare_state_eval<'a, 'bwf, 'tcx>(
    env: &BodyEnv<'a, 'bwf, 'tcx>,
    cols: &'a ColumnsData<'tcx>,
    pol_data: &PoloniusData<'tcx>,
    loans_data: &LoansData<'a, 'tcx>,
    stores: &'a crate::facts::repoints::IncomingStores<'a, 'tcx>,
    holders_data: &HoldersData<'tcx>,
    events_data: &EventsData<'tcx>,
    cursors: &mut FlowCursors<'_, 'bwf, 'tcx>,
) -> (StateLookups<'a, 'tcx>, StateCaches<'bwf, 'tcx>) {
    let tcx = env.tcx;
    let bwf = env.bwf;
    let body = env.body;
    let cx = env.cx;
    let runs = env.runs;
    let move_data = env.move_data;
    let columns = &cols.columns;
    let synth = &cols.synth;
    let for_loops = &pol_data.for_loops;
    let untracked = &pol_data.untracked;
    let base = pol_data.base;
    let loans = &loans_data.loans;
    let evs = &loans_data.evs;
    let reference_slots = &loans_data.reference_slots;
    let drop_origins = &holders_data.drop_origins;
    let reassign_drop_holders = &holders_data.reassign_drop_holders;
    let iterators = &holders_data.iterators;
    let synthetic_places = &events_data.synthetic_places;
    let storage = &mut cursors.storage;
    let ty_info = |ty: Ty<'tcx>| env.ty_info(ty);
    let option_ref_region = |ty: Ty<'tcx>| env.option_ref_region(ty);
    let drop_route = |loc: Location, exits: &[(usize, Location)]| env.drop_route(loc, exits);
    let _ = (stores, evs, drop_route);
    // ---- per-row state ------------------------------------------------------------
    let first_line = cx.r.line_lo(body.span);
    let last_line = cx.r.line_hi(body.span);
    // Follow incoming paths backwards to the reservation sites. If a
    // path gets to the body entry without crossing one of this set of
    // live loans, the column is only possibly borrowed there. Checking
    // the set together handles arms that each borrow the same column.
    let issued: BTreeMap<_, _> = bwf.borrow_set.location_map().iter().enumerate().map(|(i, (loc, _))| (*loc, i)).collect();
    let option_places: Vec<_> = columns.iter().chain(synth).filter_map(|(_, place, name)| {
        let ty = place.ty(&body.local_decls, tcx).ty;
        let region = option_ref_region(ty)?;
        Some((*place, name, ty_info(ty).0, region_vid(region).map(Origin::from)))
    }).collect();
    let option_columns: BTreeSet<&str> = option_places.iter().map(|(_, name, _, _)| name.as_str()).collect();
    let option_copy = |place| option_places.iter().find(|(p, _, _, _)| *p == place).map(|(_, _, copy, _)| *copy);
    let mut uniform_option_refs = BTreeMap::new();
    for (_, place, name) in columns.iter().chain(synth).filter(|(_, _, name)| option_columns.contains(name.as_str())) {
        let copy = option_copy(*place);
        uniform_option_refs.entry(name.clone()).and_modify(|previous| {
            if *previous != copy { *previous = None; }
        }).or_insert(copy);
    }
    let uniform_option_refs = uniform_option_refs.into_iter().filter_map(|(name, copy)| Some((name, copy?))).collect();
    let option_borrows: Vec<_> = bwf.borrow_set.location_map().iter().enumerate().filter_map(|(id, (loc, borrow))| {
        let (place, name, _, origin) = option_places.iter().find(|(p, _, _, _)| *p == borrow.borrowed_place())?;
        Some((id, *loc, place.local, *name, (*origin)?))
    }).collect();
    let option_refs: Vec<_> = cx.names.locals.keys().filter_map(|&local| {
        let TyKind::Ref(outer, inner, _) = body.local_decls[local].ty.kind() else { return None };
        let inner = option_ref_region(*inner)?;
        Some((local, Origin::from(region_vid(*outer)?), Origin::from(region_vid(inner)?)))
    }).collect();
    let option_fields: Vec<_> = option_places.iter().filter_map(|(p, name, _, origin)| {
        (!p.projection.is_empty()).then_some((p.local, *name, (*origin)?))
    })
        .collect();

    let _ = option_copy;
    let take_calls: BTreeSet<_> = runs.iter().copied().filter(|&bb| {
        let data = &body.basic_blocks[bb];
        !data.is_cleanup && matches!(&data.terminator().kind, TerminatorKind::Call { func, target: Some(_), .. }
            if manually_drop_take(tcx, body, func))
    }).map(|bb| body.terminator_loc(bb)).collect();
    let manually_taken = manually_taken(&cx, &take_calls);
    let drop_holders_at_reassign: Vec<_> = reassign_drop_holders.iter().filter_map(|(local, loans)|
        Some((*local, cx.names.locals.get(local)?, drop_origins.get(local)?, loans))
    ).collect();
    let iterator_paths: Vec<_> = iterators.iter().filter_map(|&local|
        Some((local, move_data.rev_lookup.find_local(local)?))).collect();
    let item_moves: BTreeMap<_, _> = for_loops.iter().flat_map(|it| {
        it.bindings.iter().filter(|binding| body.local_decls[binding.local].ty.ref_mutability().is_some_and(|m| m.is_mut()))
            .filter_map(|binding| Some(((it.storage, binding.at), crate::facts::iterators::consumed_item(body, binding, it.next)?)))
    }).collect();
    let iterator_move_edges: Vec<_> = item_moves.iter().flat_map(|(&(storage, _), &at)|
        cx.r.real_succs(at).into_iter().map(move |to| (storage, at, to))).collect();
    // Universal origins can relate independent parameters with the same
    // lifetime. An unchanged argument's value cannot contain a loan
    // issued by this body, even if its origin contains the loan.
    let assigned_locals: BTreeSet<_> = move_data.inits.iter().filter_map(|init|
        matches!(init.location, rustc_mir_dataflow::move_paths::InitLocation::Statement(_))
            .then(|| move_data.move_paths[init.path].place.local)).collect();
    let unchanged_arguments: BTreeSet<_> = body.args_iter().filter(|arg|
        !assigned_locals.contains(arg) && !stores.addressed.iter().any(|place| place.local == *arg)
            && matches!(body.local_decls[*arg].ty.kind(), TyKind::Ref(_, pointee, _) if regions_of(*pointee).is_empty()))
        .collect();
    let caller_reborrows: Vec<_> = untracked.iter().enumerate().filter_map(|(i, loan)| {
        let local = loan.param.filter(|local| unchanged_arguments.contains(local))?;
        let caller = base + i;
        let children: Vec<_> = loans.iter().filter(|loan| loan.lender_local == Some(local)
            && loan.made_through.contains(&caller)).map(|loan| loan.loan).collect();
        (!children.is_empty()).then_some((local, caller, children))
    }).collect();
    let mut entries: BTreeMap<usize, BTreeSet<Location>> = BTreeMap::new();
    let mut forward_edges = BTreeMap::<_, Vec<_>>::new();
    let start = Location::START;
    entries.entry(cx.row_of(start)).or_default().insert(start);
    for (&from, &row) in &cx.rows.row {
        if !runs.contains(&from.block) { continue; }
        for to in cx.r.real_succs(from) {
            if let Some(&next) = cx.rows.row.get(&to) {
                if next > row && !cx.rows.exit_only.contains(&to) && !cx.rows.early_exit.contains_key(&to)
                    && !cx.rows.shared_exits.get(&to).is_some_and(|sites| drop_route(to, sites) == DropRoute::ExitOnly) {
                    entries.entry(next).or_default().insert(to);
                    if env.executes_edge(from, to) {
                        forward_edges.entry(row).or_default().push((from, to, next));
                    }
                }
            }
        }
    }
    // A source row can join the end of a local's scope with a path
    // that bypassed its declaration. Only exclude entry locations where
    // MIR proves its storage dead. A location with both incoming paths
    // retains both in the initialization dataflow.
    let mut scoped_entries = BTreeMap::new();
    for (&line, entries) in &entries {
        for ev in evs.get(&line).into_iter().flatten() {
            let Fact::Drop { path, how: DropHow::Drops, early_exit: None, at_reassign: false, .. } = &ev.fact else { continue };
            let Some(local) = ev.changed_local().filter(|_| ev.drop_route == DropRoute::Normal) else { continue };
            let active: Vec<_> = entries.iter().copied().filter(|&at| {
                storage.seek_before_primary_effect(at);
                storage.get().contains(local)
            }).collect();
            if !active.is_empty() && active.len() < entries.len() {
                scoped_entries.entry(line).or_insert_with(BTreeMap::new).insert((local, path.clone()), active);
            }
        }
    }
    // A reborrow does not prevent writing a new reference into an
    // unborrowed slot. Stop the backward slice at the actual MIR writes
    // or at the issue of this loan, keeping the two generations distinct.
    let reference_writes: Vec<_> = body.basic_blocks.iter_enumerated()
        .filter(|(bb, _)| runs.contains(bb)).flat_map(|(bb, block)| {
            let normal_result = match block.terminator().kind {
                TerminatorKind::Call { destination, target: Some(target), .. } =>
                    Some((body.terminator_loc(bb), Some(target), destination)),
                _ => None,
            };
            block.statements.iter().enumerate().filter_map(move |(statement_index, st)| {
                let StatementKind::Assign(pair) = &st.kind else { return None };
                Some((Location { block: bb, statement_index }, None, pair.0))
            }).chain(normal_result)
        }).filter(|&(_, _, dest)| reference_slots.iter().any(|(slot, _, _)|
            place_under(*slot, dest) || (place_under(dest, *slot) && dest.ty(body, tcx).ty.is_ref())))
        .collect();
    let reborrow_slots: BTreeMap<_, _> = bwf.borrow_set.location_map().iter().filter_map(|(at, borrow)| {
        let place = borrow.borrowed_place();
        let index = place.projection.iter().rposition(|p| p == ProjectionElem::Deref)?;
        let slot = Place { local: place.local, projection: tcx.mk_place_elems(&place.projection[..index]) };
        slot.ty(body, tcx).ty.is_ref().then_some((*at, slot))
    }).collect();

    // An escaped address can let another place overwrite a reference
    // slot. Only trace slots whose storage is reached directly.
    let address_taken: Vec<_> = body.basic_blocks.iter().flat_map(|block| &block.statements).filter_map(|stmt| {
        let StatementKind::Assign(assign) = &stmt.kind else { return None };
        match assign.1 {
            Rvalue::Ref(_, BorrowKind::Mut { .. }, place) | Rvalue::RawPtr(_, place) if !place.is_indirect() => Some(place),
            _ => None,
        }
    }).collect();
    let direct_slots: BTreeMap<_, _> = reference_slots.iter().filter_map(|(place, name, _)| {
        (!place.is_indirect()
            && !address_taken.iter().any(|&address| place_under(*place, address)))
            .then_some(((place.local, name.as_str()), *place))
    }).collect();
    let mut returned_arguments = rustc_data_structures::fx::FxHashMap::default();
    for block in body.basic_blocks.iter() {
        let TerminatorKind::Call { func, destination, .. } = &block.terminator().kind else { continue };
        if !destination.ty(&body.local_decls, tcx).ty.is_ref() { continue; }
        if let Some((def, _)) = func.const_fn_def() {
            returned_arguments.entry(def).or_insert_with(|| crate::facts::call_wording::returned_argument(tcx, def));
        }
    }
    returned_arguments.retain(|_, argument| argument.is_some());
    let synthetic_lenders: BTreeMap<_, Vec<_>> = bwf.borrow_set.location_map().iter().enumerate()
        .filter_map(|(id, (_, borrow))| {
            let borrowed = borrow.borrowed_place();
            let places: Vec<_> = synthetic_places.iter().filter(|(key, place)| key.local == borrowed.local
                && places_conflict(tcx, body, borrowed, **place, PlaceConflictBias::Overlap))
                .map(|(key, _)| key).collect();
            (!places.is_empty()).then_some((id, places))
        }).collect();
    let liveness = crate::facts::liveness::Liveness::new(tcx, body, bwf);

    let _ = (assigned_locals, start);
    let drop_holders_at_reassign = drop_holders_at_reassign
        .into_iter().map(|(l, n, o, s)| (l, n, o.clone(), s.clone())).collect();
    let synthetic_lenders = synthetic_lenders
        .into_iter().map(|(id, ps)| (id, ps.into_iter().cloned().collect())).collect();
    let lookups = StateLookups {
        first_line,
        last_line,
        issued,
        option_places,
        option_columns,
        uniform_option_refs,
        option_borrows,
        option_refs,
        option_fields,
        take_calls,
        manually_taken,
        drop_holders_at_reassign,
        iterator_paths,
        item_moves,
        iterator_move_edges,
        unchanged_arguments,
        caller_reborrows,
        entries,
        forward_edges,
        scoped_entries,
        reference_writes,
        reborrow_slots,
        address_taken,
        direct_slots,
        returned_arguments,
        synthetic_lenders,
    };
    let caches = StateCaches {
        ways: None,
        summaries: Default::default(),
        value_types: Default::default(),
        liveness,
        last: State::default(),
    };
    (lookups, caches)
}

impl<'e, 'a, 'bwf, 'tcx> StateEval<'e, 'a, 'bwf, 'tcx> {
    /// Computes the complete `State` snapshot at `exits` by running Stages 7b1–7b4.
    pub(super) fn state_at(
        &mut self,
        exits: &[Location],
        after: bool,
        imaginary: bool,
        runtime: Option<&[Location]>,
        adjacent: Option<&BTreeMap<Location, Location>>,
        point: Option<SegmentPoint>,
    ) -> State {
        crate::work::work(crate::work::Work::State, (self.cols.columns.len() + self.cols.synth.len()) * exits.len().max(1));
        let mut work = self.eval_columns_and_synth(exits, after, imaginary, runtime, point);
        self.eval_live_loans(&mut work, exits, after, imaginary, adjacent, point);
        self.eval_polonius_holders(&mut work, exits, after, imaginary, adjacent, point);
        self.finalize_state_cells(&mut work, exits, after, imaginary, point);
        // (The point asked before is the one next to it nearly always.)
        work.st.join(&self.caches.last);
        self.caches.last = work.st.clone();
        work.st
    }

    /// Stage 7b1: evaluates initialization/move state, move causes, next-assignment lookahead,
    /// `holder_types`, and `reference_types` for every real and synthetic column.
    fn eval_columns_and_synth(
        &mut self,
        exits: &[Location],
        after: bool,
        imaginary: bool,
        runtime: Option<&[Location]>,
        point: Option<SegmentPoint>,
    ) -> StateWork {
        let env = self.env;
        let tcx = env.tcx;
        let body = env.body;
        let typing_env = env.typing_env;
        let move_data = env.move_data;
        let rt_md = env.rt_md;


        let columns = &self.cols.columns;
        let synth = &self.cols.synth;
        let reference_slots = &self.loans_data.reference_slots;
        let option_columns = &self.lookups.option_columns;
        let column_name = |mpi: MovePathIndex| self.cols.column_name(mpi);
        let option_copy = |place: Place<'tcx>| self.lookups.option_copy(place);
        let array_len = |place: Place<'tcx>| env.array_len(place);
        let runtime_locations = |loc: Location| env.runtime_locations(loc);
        let can_walk_back = |loc: Location, imaginary: bool| env.can_walk_back(loc, imaginary);
        let predecessors = |loc: Location| env.predecessors(loc);
        let rest_how = |rt: &mut Flow<'_, '_, 'tcx>, at: &[Location], after: bool, top: MovePathIndex| self.drop_ctx.rest_how(rt, at, after, top);
        let array_indices = |place: Place<'tcx>, part: Place<'tcx>, len: usize| self.drop_ctx.array_indices(place, part, len);
        let storage = &mut self.cursors.storage;
        let flow = &mut self.cursors.flow;
        let mut rt = &mut self.cursors.rt;
        let lookups = self.lookups;
        let caches = &mut *self.caches;
        let mut next_assignment = |place: Place<'tcx>, exits: &[Location], after: bool| caches.next_assignment(env, lookups, place, exits, after);
        let _ = (typing_env, imaginary, can_walk_back, predecessors);
    let edge_to = match point {
        Some(SegmentPoint::Edge { to, .. }) => Some(to),
        _ => None,
    };
    let mut st = State::default();
    let mut active = BTreeMap::new();
    let mut declared = |local| *active.entry(local).or_insert_with(|| {
        exits.iter().any(|e| {
            if after { storage.seek_after_primary_effect(*e); } else { storage.seek_before_primary_effect(*e); }
            storage.get().contains(local)
        })
    });
    let mut column_locals = BTreeMap::new();
    let mut column_places: BTreeMap<String, Option<PlaceId>> = BTreeMap::new();
    let mut holder_types = BTreeMap::new();
    let mut record_type = |name: &str, place: Place<'tcx>| {
        let id = PlaceId::new(tcx, place);
        column_places.entry(name.to_owned()).and_modify(|prev| {
            if prev.as_ref() != Some(&id) { *prev = None; }
        }).or_insert(Some(id));
        column_locals.entry(name.to_owned()).and_modify(|prev| {
            if *prev != Some(place.local) { *prev = None; }
        }).or_insert(Some(place.local));
        if !option_columns.contains(name) { return; }
        let holder_type = option_copy(place)
            .map(|copy| HolderType::OptionRef { local: place.local.index(), copy })
            .or_else(|| place.ty(&body.local_decls, tcx).ty.is_primitive().then_some(HolderType::Primitive));
        // Sibling bindings can share a column. Only describe a type
        // when the active places agree on the binding.
        holder_types.entry(name.to_owned()).and_modify(|prev| {
            if *prev != holder_type { *prev = None; }
        }).or_insert(holder_type);
    };
    // The row's exits on code that runs (an arm an earlier `_` arm
    // shadows is reached only by borrowck's imaginary edges): what runs
    // is read there only.
    let default_runtime;
    let rt_exits = if let Some(runtime) = runtime {
        runtime
    } else {
        default_runtime = exits.iter().copied().flat_map(runtime_locations).collect::<Vec<_>>();
        &default_runtime
    };
    let checked_causes = flow.row_causes(exits, after);
    let real_causes = rt.row_causes(rt_exits, after);
    for (mpi, place, name) in columns {
        // A variable is a column from its declaration (`let r;`: storage
        // live, no value yet) to its scope's end.
        // Out of its scope (its storage dead): no column, whatever its
        // fields' history says.
        if !declared(place.local) {
            continue;
        }
        let s = flow.state(exits, after, *mpi);
        let rt_mpi = match rt_md.rev_lookup.find(place.as_ref()) {
            LookupResult::Exact(rm) if !rt_exits.is_empty() => Some(rm),
            _ => None,
        };
        let rt_here = rt_mpi.map(|rm| rt.state(rt_exits, after, rm));
        // Moved out (or, for `unassigned`, never given a value) on some
        // path that runs, by the runtime CFG's own move / assignment
        // dataflows.
        let rt_unassigned = rt_mpi.is_some_and(|rm| real_causes.unassigned.contains(&rm));
        // What runs, for the words (Q5 refined): moved on every real
        // execution, though borrowck's imaginary edges skip the move (an
        // or-pattern's second alternative after an irrefutable first,
        // `(x, _) | (_, x)`), reads "moved". (Uninitialized on every path
        // that runs is not enough: on one of them it may never have been
        // given a value, and then nothing was moved.)
        // Uninitialized on every path, given a value on some of them
        // (borrowck's own "moved"), but never given one on another: not
        // moved on every path (`let x; if c { x = ..; drop(x); }` after
        // the `if`): maybe (moved).
        let never_assigned_somewhere = checked_causes.unassigned.contains(mpi);
        let w = match s.history() {
            Init::Moved if never_assigned_somewhere => Init::Maybe,
            Init::Maybe
                if rt_here.as_ref().is_some_and(|r| r.may_uninit && !r.may_init && r.ever_init)
                    && !rt_unassigned =>
            {
                Init::Moved
            }
            w => w,
        };
        // A variable not assigned yet (and its fields): no column yet.
        let mut root_unassigned = || {
            columns.iter().any(|(m, rp, _)| {
                rp.local == place.local && rp.projection.len() < place.projection.len() && flow.state(exits, after, *m).history() == Init::Unassigned
            })
        };
        if !rt_exits.is_empty() && place.ty(&body.local_decls, tcx).ty.needs_drop(tcx, typing_env) {
            if let Some((all, unwind)) = next_assignment(*place, rt_exits, after) {
                st.reassigned.insert(name.clone(), all);
                if unwind { st.unwind_before_write.insert(name.clone()); }
            }
        }
        if w == Init::Unassigned && !place.projection.is_empty() && root_unassigned() {
            continue;
        }
        // State records the history the line describes. Rustc may
        // also keep a value on a false edge, or see no value at all
        // despite a mixture of histories. Keep those cases distinct.
        st.state.insert(name.clone(), w);
        if w == Init::Moved && place.ty(body, tcx).ty.is_ref() {
            if let Some(parent) = ancestors(&move_data, *mpi).into_iter().skip(1)
                .find(|&parent| flow.state(exits, after, parent).history() == Init::Moved)
                .and_then(column_name)
            {
                st.reference_moved_with.insert(name.clone(), parent);
            }
        }
        if s.history() == Init::Maybe && w == Init::Moved { st.borrowck_maybe.insert(name.clone()); }
        record_type(name, *place);
        st.observed.insert(name.clone(),s.availability());
        if w == Init::Maybe {
            // Moved on some way here, or only never assigned?
            let moved = descendants(move_data, *mpi).iter().any(|d| checked_causes.moved.contains(d));
            // Moved only on borrowck's imaginary edges (the unreachable
            // alternative), never on a path that runs: it still can't be
            // used, but nothing was moved. (A maybe that is only "never
            // assigned" on an imaginary path is `unassigned`: E0381.)
            let imaginary = moved && rt_mpi.is_some_and(|rm| descendants(rt_md, rm).iter().all(|d| !real_causes.moved.contains(d)));
            // Borrow checking may see an empty place, although every
            // path that actually runs holds a value here.
            if rt_here.as_ref().is_some_and(|r| r.history() == Init::Own) {
                st.always_assigned.insert(name.clone());
            }
            // (agg5, #995: or every path that runs gave it a value, so
            // only borrow checking's path that never runs, an
            // irrefutable `if let`'s else edge, leaves it unassigned,
            // though it may since have been dropped or moved out.)
            if !moved && rt_here.as_ref().is_some_and(|r| r.ever_init) && !rt_unassigned {
                st.assigned_on_running_paths.insert(name.clone());
            }
            if rt_mpi.is_some_and(|rm| rt_here.as_ref().is_some_and(|r| r.history() == Init::Partly)
                && rest_how(&mut rt, &rt_exits, after, rm) == DropHow::NothingToDrop) {
                st.partial_without_drop.insert(name.clone());
            }
            let mixed = moved && never_assigned_somewhere;
            let whole_move = mixed && checked_causes.moved.contains(mpi);
            if mixed {
                st.mixed_init.insert(name.clone(), MixedInit {
                    may_hold_value: s.may_init,
                    may_hold_value_at_runtime: rt_here.as_ref().map(|r| r.may_init),
                    whole_move,
                    imaginary_move: imaginary,
                    assigned_in_some_arms: false,
                });
            }
            // A move of a field doesn't move the aggregate. A path
            // that skipped assigning the whole place gives E0381
            // even if another path moved a field (E0382 for that field).
            let cause = if !moved || (mixed && !whole_move) {
                EmptyCause::Unassigned
            } else if imaginary {
                EmptyCause::Imaginary
            } else {
                EmptyCause::Moved
            };
            st.cause.insert(name.clone(), cause);
        }
        // (bkcrop1: and an enum whose payload was moved out on every path,
        // each moved part one of its own variant's fields, with nothing
        // left that has a destructor to run: it holds no resource any more,
        // and the renderer draws it so, `single/render.rs`. Not a struct or
        // tuple one of whose fields is such an enum: it still owns its
        // other fields.)
        // (geo11: a moved part may lie deeper in the variant's payload,
        // field 0 of a `Some((String, i32))`, `let Some((a, n)) = p`: up to
        // the place through fields and variants only, never through a
        // `Box`'s deref, whose allocation the place still owns. What is
        // left having nothing to drop is `rest_how`'s, below.)
        let in_payload = |m: &MovePathIndex| {
            let mut at = *m;
            loop {
                let Some(parent) = move_data.move_paths[at].parent else { break false };
                if !matches!(move_data.move_paths[at].place.projection.last(),
                    Some(rustc_middle::mir::ProjectionElem::Field(..) | rustc_middle::mir::ProjectionElem::Downcast(..))) { break false; }
                if parent == *mpi { break true; }
                at = parent;
            }
        };
        let is_enum = place.ty(body, tcx).ty.ty_adt_def().is_some_and(|def| def.is_enum());
        // (geo11 item 2: an enum whose moved or maybe-moved parts all lie in
        // its payloads, `opt` after `else if let Some(x) = opt { .. }`: the
        // renderer draws it as a value that may have been moved is, up to a
        // scope end whose drop flag drops what may be left; a struct or
        // tuple keeps the owner's style there, it still owns its other
        // fields.)
        if is_enum && (w == Init::Partly || w == Init::Own) && !(s.sub_moved.is_empty() && s.sub_maybe.is_empty())
            && s.sub_moved.iter().chain(s.sub_maybe.iter()).all(&in_payload) {
            st.enum_payload_part.insert(name.clone());
        }
        if w == Init::Partly && s.sub_maybe.is_empty() && !s.sub_moved.is_empty()
            && is_enum
            && s.sub_moved.iter().all(&in_payload)
            && rt_mpi.is_some_and(|rm| rt_here.as_ref().is_some_and(|r| r.history() == Init::Partly)
                && rest_how(&mut rt, &rt_exits, after, rm) == DropHow::NothingToDrop) {
            st.partial_without_drop.insert(name.clone());
        }
        if (w == Init::Partly || w == Init::Own) && (!s.sub_moved.is_empty() || !s.sub_maybe.is_empty()) {
            // A part borrowck counts as moved on some paths only is moved
            // for sure when only its imaginary edges skip the move (an
            // irrefutable `if let (p, q) = pair && ..`'s `else`): which
            // parts are gone is what runs.
            let mut surely_gone = |m: MovePathIndex| match rt_md.rev_lookup.find(move_data.move_paths[m].place.as_ref()) {
                LookupResult::Exact(rm) if !rt_exits.is_empty() => {
                    let r = rt.state(rt_exits, after, rm);
                    r.may_uninit && !r.may_init
                }
                _ => false,
            };
            let (rt_moved, still_maybe): (Vec<MovePathIndex>, Vec<MovePathIndex>) =
                s.sub_maybe.iter().copied().partition(|m| surely_gone(*m));
            // Constant-index move paths from array patterns (including
            // a rest pattern) have no field column. Name a direct
            // element from its MIR projection and the array length.
            let part_names = |m: &MovePathIndex| -> Vec<String> {
                if let Some(n) = column_name(*m) { return vec![n]; }
                let mp = move_data.move_paths[*m].place;
                let Some(n) = array_len(*place).filter(|&n| n <= crate::facts::schema::MAX_NAMED_ARRAY_LEN) else { return vec![] };
                array_indices(*place, mp, n).into_iter().flatten().map(|i| format!("{name}[{i}]")).collect()
            };
            let mut parts = Parts {
                moved: s.sub_moved.iter().chain(rt_moved.iter()).flat_map(part_names).collect(),
                maybe: still_maybe.iter().flat_map(part_names).collect(),
            };
            parts.moved.sort();
            parts.maybe.sort();
            // A part with no name (an enum payload, `(q.a[_] as
            // Some).0`): borrowck's dataflow counts a variant's payload
            // uninitialized wherever the value is another variant, so
            // its moved / maybe can't tell "moved on every path" from
            // "not that variant" there. Whether some path that runs
            // reaches here without moving it (walking back from here to
            // an assignment of it or the fn's entry before any move of
            // it) decides: then "part of it may have been moved out".
            let move_skippable = |m: MovePathIndex| -> bool {
                let anc = ancestors(&move_data, m);
                let moves_it = |l: Location| move_data.loc_map[l].iter().any(|mo| anc.contains(&move_data.moves[*mo].path));
                let inits_it = |l: Location| move_data.init_loc_map[l].iter().any(|ii| anc.contains(&move_data.inits[*ii].path));
                let mut work: Vec<(Location, bool)> = exits.iter().map(|l| (*l, after)).collect();
                let mut seen = BTreeSet::new();
                while let Some((loc, inclusive)) = work.pop() {
                    if !can_walk_back(loc, imaginary) || !seen.insert((loc, inclusive)) {
                        continue;
                    }
                    if inclusive && moves_it(loc) {
                        continue;
                    }
                    if inclusive && inits_it(loc) {
                        return true;
                    }
                    if loc.statement_index > 0 {
                        work.push((Location { statement_index: loc.statement_index - 1, ..loc }, true));
                    } else if loc.block == rustc_middle::mir::START_BLOCK {
                        return true;
                    } else {
                        work.extend(predecessors(loc).iter().map(|&bb| (body.terminator_loc(bb), true)));
                    }
                }
                false
            };
            if s.sub_moved.iter().chain(rt_moved.iter()).chain(still_maybe.iter())
                .any(|m| part_names(m).is_empty() && move_skippable(*m))
            {
                st.unnamed_maybe.insert(name.clone());
            }
            st.parts.insert(name.clone(), parts);
        }
    }
    for (parent, fp, name) in synth {
        if !declared(fp.local) { continue; }
        let Some(pn) = column_name(*parent) else { continue };
        let Some(pw) = st.state.get(&pn).copied() else { continue };
        // A field reached through a reference (`self.a`, `r.a`) is a
        // place only while the reference holds one: after `let t = r;`
        // the fields are still the referent's, not moved.
        let through_ref = {
            let mut ty = body.local_decls[fp.local].ty;
            let mut any = false;
            for e in fp.projection.iter() {
                if e == ProjectionElem::Deref && ty.is_ref() {
                    any = true;
                }
                ty = match e {
                    ProjectionElem::Field(_, t) => t,
                    ProjectionElem::Deref => ty.builtin_deref(true).unwrap_or(ty),
                    _ => ty,
                };
            }
            any
        };
        if through_ref && pw != Init::Own {
            continue;
        }
        if !through_ref && fp.ty(&body.local_decls, tcx).ty.needs_drop(tcx, typing_env) {
            if let Some((all, unwind)) = next_assignment(*fp, rt_exits, after) {
                st.reassigned.insert(name.clone(), all);
                if unwind { st.unwind_before_write.insert(name.clone()); }
            }
        }
        // A field without its own move path may still be initialized
        // when a sibling's move affects the tracked parent's state.
        // Ask whether the ancestor itself was ever empty.
        let live_sibling = !through_ref && pw == Init::Maybe
            && !checked_causes.moved.contains(parent) && !checked_causes.unassigned.contains(parent);
        st.state.insert(name.clone(), if pw == Init::Partly || live_sibling { Init::Own } else { pw });
        // This field has no separate move path. Partial availability
        // of its parent concerns tracked siblings. A whole-parent move
        // still invalidates the field.
        if let Some(raw)=st.availability(&pn) {
            st.observed.insert(name.clone(),match raw{
                Availability::Partial=>Availability::Whole,
                _ if live_sibling=>Availability::Whole,
                a=>a,
            });
        }
        record_type(name, *fp);
        if live_sibling { continue; }
        if pw == Init::Moved && fp.ty(body, tcx).ty.is_ref() {
            st.reference_moved_with.insert(name.clone(), pn.clone());
        }
        if let Some(c) = st.cause.get(&pn).copied() {
            // An untracked field can inherit a possible move of its
            // parent even when the runtime moves only a sibling.
            let imaginary = c == EmptyCause::Moved && !through_ref && !rt_exits.is_empty()
                && match rt_md.rev_lookup.find(fp.as_ref()) {
                    LookupResult::Parent(Some(rm)) => {
                        !real_causes.moved.contains(&rm) && !real_causes.unassigned.contains(&rm)
                    }
                    _ => false,
                };
            // A sibling move can affect the parent's usability without
            // moving this field. Only a move of its tracked ancestor
            // can give this synthesized field a mixed history.
            let mut cause = if imaginary { EmptyCause::Imaginary } else { c };
            if let Some(mixed) = st.mixed_init.get(&pn).copied().filter(|_| !through_ref) {
                if mixed.whole_move {
                    st.mixed_init.insert(name.clone(), mixed);
                } else {
                    cause = EmptyCause::Unassigned;
                }
            }
            st.cause.insert(name.clone(), cause);
        }
    }
    // When different locals are active on different paths the column has no single state.
    st.locals = column_locals.into();
    st.places = column_places.into_iter().filter_map(|(name, place)| Some((name, place?))).collect();
    st.state.retain(|name, _| st.locals.get(name) != Some(&None));
    st.holder_types = holder_types.into_iter().filter_map(|(name, ty)| Some((name, ty?))).collect();
    st.reference_types = reference_slots.iter().filter_map(|(slot, name, kind)|
        (st.locals.get(*name) == Some(&Some(slot.local))).then_some(((*name).clone(), *kind))).collect();

        let rt_exits_owned = rt_exits.to_vec();
        StateWork {
            st,
            active,
            edge_to,
            rt_exits: rt_exits_owned,
            boundaries: Vec::new(),
            live: BTreeMap::new(),
        }
    }

    /// Stage 7b2: builds synthetic temporary cells, collects live tracked and untracked
    /// loans at `exits` (and adjacent successors), and populates `st.lent` and `st.reserved`.
    fn eval_live_loans(
        &mut self,
        work: &mut StateWork,
        exits: &[Location],
        after: bool,
        imaginary: bool,
        adjacent: Option<&BTreeMap<Location, Location>>,
        point: Option<SegmentPoint>,
    ) {
        let env = self.env;
        let tcx = env.tcx;
        let bwf = env.bwf;
        let body = env.body;
        let cx = env.cx;
        let runs = env.runs;

        let table = bwf.location_table.as_ref();
        let columns = &self.cols.columns;
        let synth = &self.cols.synth;
        let pol = &self.pol_data.pol;
        let spol = &self.pol_data.spol;
        let origins_of = &self.pol_data.origins_of;
        let loans = &self.loans_data.loans;
        let reference_slots = &self.loans_data.reference_slots;
        let activation = &self.loans_data.activation;
        let reborrows = &self.loans_data.reborrows;
        let exec_order = &self.loans_data.exec_order;
        let stores = self.stores;
        let direct = self.direct;
        let synthetic_places = &self.events_data.synthetic_places;
        let iterator_paths = &self.lookups.iterator_paths;
        let iterator_move_edges = &self.lookups.iterator_move_edges;
        let unchanged_arguments = &self.lookups.unchanged_arguments;
        let direct_slots = &self.lookups.direct_slots;
        let reborrow_slots = &self.lookups.reborrow_slots;
        let synthetic_lenders = &self.lookups.synthetic_lenders;
        let holders_at = |p: Point, loan: BorrowIndex| self.pol_data.holders_at(p, loan);
        let holder_label = |place: &PlaceId| env.holder_label(place);
        let untracked_at = |p: Point| self.pol_data.untracked_at(&self.loans_data.unused, p);
        let held_by = |local: Local, p: Point| self.pol_data.held_by(local, p);
        let primary_holder = |l: &LoanInfo| LoansData::primary_holder(env, self.pol_data, l);
        let loan_holder = |l: &LoanInfo| LoansData::loan_holder(env, self.pol_data, l);
        let ldom = |a: Location, b: Location| env.ldom(a, b);
        let replaced_since = |slot: Place<'tcx>, issue: Location, exits: &[Location], after: bool, imaginary: bool, successor: Option<BasicBlock>| {
            self.lookups.replaced_since(env, slot, issue, exits, after, imaginary, successor)
        };
        let mut flow = &mut self.cursors.flow;
        let inscope = &mut self.cursors.inscope;
        let st = &mut work.st;
        let edge_to = work.edge_to;
        let _ = (runs, columns, synth, pol, spol, origins_of, reference_slots, activation, reborrows, exec_order, stores, direct, direct_slots, reborrow_slots, synthetic_lenders, unchanged_arguments, held_by, ldom, point);
    let moved_set = (!synthetic_places.is_empty()).then(|| flow.row_causes(exits, after).moved);
    let mut moved = |m: MovePathIndex| moved_set.as_ref().is_some_and(|set| set.contains(&m));
    st.synthetic = synthetic_places.iter().filter_map(|(key, &place)| {
        let cell = temporaries::synthetic_cell(tcx, &mut flow, place, exits, after, &mut moved)?;
        Some((key.clone(), cell))
    }).collect();
    // Loans in scope where the next row starts on the same path: in
    // scope after the exit and still at the successor (a loan whose last
    // use is on this row is out of scope there; another path's loan
    // that joins at the successor is not on this one).
    let mut live = BTreeMap::<usize, BTreeSet<(Location, bool)>>::new();
    let mut boundaries = Vec::new();
    for e in exits {
        if !after {
            boundaries.push((*e, false));
            inscope.seek_before_primary_effect(*e);
            for loan in inscope.get().iter() {
                live.entry(loan.index()).or_default().insert((*e, false));
            }
            continue;
        }
        let line = cx.row_of(*e);
        let succs = adjacent.map_or_else(|| cx.r.real_succs(*e), |next| vec![next[e]]);
        let later: Vec<Location> = succs.iter().copied()
            .filter(|s| cx.row_of(*s) != line && exec_order.strictly_acyclic_reaches(*e, *s)).collect();
        let at = match point {
            Some(SegmentPoint::Edge { to, .. }) => vec![to],
            Some(_) => Vec::new(),
            None if later.is_empty() => succs,
            None => later,
        };
        boundaries.push((*e, true));
        inscope.seek_after_primary_effect(*e);
        let after: BTreeSet<usize> = inscope.get().iter().map(|b| b.index()).collect();
        if at.is_empty() {
            for &loan in &after {
                live.entry(loan).or_default().insert((*e, true));
            }
        }
        for s in at {
            boundaries.push((s, false));
            inscope.seek_before_primary_effect(s);
            for loan in inscope.get().iter().map(|b| b.index()).filter(|b| after.contains(b)) {
                live.entry(loan).or_default().extend([(*e, true), (s, false)]);
            }
        }
    }
    // (lfR, R4/R5: the reborrow lane. An untracked loan that lends a
    // column, a shared reborrow `&*r` of a reference binding, is live
    // where the untracked loans' Polonius run keeps it in some origin,
    // as a tracked loan is where borrowck keeps it in scope.)
    if let Some(t) = table.filter(|_| loans.iter().any(|l| l.source == LoanSource::Untracked && !l.columns.is_empty())) {
        let laned = |b: &BorrowIndex| loans.iter().any(|l| l.loan == b.index() && l.source == LoanSource::Untracked && !l.columns.is_empty());
        for e in exits {
            if !after {
                for b in untracked_at(t.start_index(*e)).iter().filter(|b| laned(b)) {
                    live.entry(b.index()).or_default().insert((*e, false));
                }
                continue;
            }
            let line = cx.row_of(*e);
            let succs = adjacent.map_or_else(|| cx.r.real_succs(*e), |next| vec![next[e]]);
            let later: Vec<Location> = succs.iter().copied()
                .filter(|s| cx.row_of(*s) != line && exec_order.strictly_acyclic_reaches(*e, *s)).collect();
            let at = match point {
                Some(SegmentPoint::Edge { to, .. }) => vec![to],
                Some(_) => Vec::new(),
                None if later.is_empty() => succs,
                None => later,
            };
            let here: BTreeSet<BorrowIndex> = untracked_at(t.mid_index(*e)).into_iter().filter(|b| laned(b)).collect();
            if at.is_empty() {
                for b in &here { live.entry(b.index()).or_default().insert((*e, true)); }
            }
            for s in at {
                for b in untracked_at(t.start_index(s)).iter().filter(|b| here.contains(b)) {
                    live.entry(b.index()).or_default().extend([(*e, true), (s, false)]);
                }
            }
        }
    }
    for l in loans {
        let Some(live_on) = live.get(&l.loan) else { continue };
        // Who holds it here (Polonius: whose origins contain it after
        // the row's exits); the call / macro it went to otherwise.
        let mut now: Vec<PlaceId> = Vec::new();
        let current_holders = |e: Location, id: BorrowIndex| {
            let Some(t) = table else { return Vec::new() };
            let mut holders = holders_at(if after { t.mid_index(e) } else { t.start_index(e) }, id);
            if let Some(SegmentPoint::Edge { to, .. }) = point {
                let next = holders_at(t.start_index(to), id);
                holders.retain(|holder| next.contains(holder));
            }
            holders
        };
        if table.is_some() {
            for e in exits {
                for h in current_holders(*e, BorrowIndex::from_usize(l.loan)) {
                    if !now.contains(&h) {
                        now.push(h);
                    }
                }
            }
        }
        // (hfix1 C4: a cell's holders are the variables rustc counts as
        // using the loan after the cell's exits (`NllRows::used_from`, by
        // location: before them, for a cell before its row), not one whose
        // origin still has the loan there with no use left (`pair` after
        // `let Some((x, y)) = pair` copied its references into x and y):
        // the variables stored by then that use it later replace it.)
        let nll_rows = &self.pol_data.nll_rows;
        let nll_after = nll_rows.tracks(l.loan);
        // (Only a variable that has a value there: an arm's binding not yet
        // bound, `x2` of `Some(x2) => {}`, stays, for the renderer to say
        // what keeps the loan until then, "o stays borrowed while the
        // match uses it", `holder_never_uses`.)
        let unused = |local: Local| nll_after && nll_rows.names.contains_key(&local)
            && exits.iter().all(|e| nll_rows.stored_by(*e, local, !after) && !nll_rows.used_from(*e, local, !after));
        let keepers: Vec<Local> = if nll_after {
            exits.iter().flat_map(|e| nll_rows.keepers_at(l.loan, *e, !after, &|x| unused(x) || l.columns.iter().any(|c| c.local == x)))
                .collect::<BTreeSet<_>>().into_iter().collect()
        } else { Vec::new() };
        let stale = unused;
        if now.iter().any(|h| stale(h.local)) {
            now.retain(|h| !stale(h.local));
            for k in &keepers { if !now.iter().any(|h| h.local == *k) { now.push(PlaceId::local(*k)); } }
        }
        let first = loan_holder(l);
        let primary = primary_holder(l);
        let primary_stale = primary.as_ref().is_some_and(|h| stale(h.local));
        let primary = primary.filter(|_| !primary_stale);
        // (fubatch1 item 1: the borrow checker's holders after a store
        // through a reference into a holder, `mem::swap(&mut r1, &mut
        // r2)`, `*r2 = &mut b`: both lifetimes keep both loans, but the
        // holder whose reference is this loan's, by the slot's value
        // after the row (`DirectHolders`), is the one that holds it.)
        let contains = |h: &PlaceId| -> Option<bool> {
            let slot = crate::facts::draw_model::mir_place(tcx, body, h).filter(|p| decl_place_ty(tcx, body, *p).is_ref())?;
            if stores.writes.writing(slot.local).is_empty() && primary.as_ref() != Some(h) { return None; }
            let mut all = None;
            for e in exits {
                let next = if !after { *e } else if e.statement_index < body[e.block].statements.len() { e.successor_within_block() } else {
                    match body[e.block].terminator().kind { TerminatorKind::Call { target: Some(bb), .. } => bb.start_location(), _ => return None }
                };
                let value = direct.before(next, slot);
                if value.unknown || value.unpictured || !value.calls.is_empty() || value.loans.is_empty() { return None; }
                let here = value.loans.contains(&l.loan) || value.retained.contains_key(&l.loan);
                if all.is_some_and(|a| a != here) { return None; }
                all = Some(here);
            }
            all
        };
        let rewritten = primary.as_ref().filter(|h| now.contains(h))
            .and_then(|h| crate::facts::draw_model::mir_place(tcx, body, h))
            .is_some_and(|slot| !stores.writes.writing(slot.local).is_empty())
            && primary.as_ref().and_then(contains) == Some(false);
        // (Where no holder's value has it, one the borrow checker keeps it
        // for other than the rewritten one, `z` for `*z = &c` into y.)
        let holding = if rewritten {
            now.iter().find(|h| contains(h) == Some(true)).or_else(|| now.iter().find(|h| Some(*h) != primary.as_ref())).cloned()
        } else { None };
        let use_primary = holding.is_none() && !primary_stale && (now.is_empty() || primary.as_ref().is_some_and(|h| now.contains(h)));
        let shown = holding.or_else(|| now.first().cloned());
        let holder_place = if use_primary { primary } else { shown.clone() };
        let holder = if use_primary { first } else { shown.as_ref().and_then(|h| holder_label(h)).unwrap_or_default() };
        let mut current = BTreeSet::new();
        let mut current_places = BTreeSet::new();
        let iterator = table.and_then(|t| {
            let mut carrying = iterator_paths.iter().filter(|&&(local, path)| {
                let holds_at = |&(at, after): &(Location, bool)| {
                    let point = if after { t.mid_index(at) } else { t.start_index(at) };
                    held_by(local, point).contains(&l.loan) && flow.state(&[at], after, path).history() == Init::Own
                };
                // An exit from the loop can end a shared loan on one
                // edge while the iterator keeps it on the continuing edge.
                if l.kind == FactBorrowKind::Shared {
                    live_on.iter().all(holds_at)
                } else {
                    boundaries.iter().all(holds_at)
                }
            });
            let &(local, _) = carrying.next()?;
            carrying.next().is_none().then_some(local)
        });
        let iterator_handoff = iterator.and_then(|local| {
            let mut moves = iterator_move_edges.iter().filter(|&&(storage, at, to)| storage == local
                && boundaries.iter().all(|&(point, after)| (after && point == at) || ldom(to, point)));
            let &(_, at, to) = moves.next()?;
            moves.all(|&edge| edge == (local, at, to)).then_some((at, to))
        });
        if let (Some(pol), Some(t)) = (&pol, table) {
            let id = BorrowIndex::from_usize(l.loan);
            for e in exits {
                let point = if after { t.mid_index(*e) } else { t.start_index(*e) };
                let Some(origins) = pol.origin_contains_loan_at.get(&point) else { continue };
                let carries = |o: &Origin| origins.get(o).is_some_and(|ls| ls.contains(&id))
                    && edge_to.is_none_or(|to| pol.origin_contains_loan_at.get(&t.start_index(to))
                        .and_then(|os| os.get(o)).is_some_and(|ls| ls.contains(&id)));
                for (local, os) in origins_of {
                    if !os.iter().any(carries) { continue; }
                    let n = cx.names.locals[local].clone();
                    if st.locals.get(&n) != Some(&Some(*local)) || st.state.get(&n) != Some(&Init::Own) { continue; }
                    if l.runs { st.holder_sources.entry(n.clone()).or_default().insert(l.loan); }
                    let mut fields = Vec::new();
                    for (_, fp, field) in columns.iter().chain(synth) {
                        if fp.projection.is_empty() || fp.local != *local || st.state.get(field) != Some(&Init::Own) {
                            continue;
                        }
                        if let TyKind::Ref(region, ..) = fp.ty(&body.local_decls, tcx).ty.kind() {
                            if let rustc_middle::ty::ReVar(origin) = region.kind() {
                                if carries(&origin.into()) {
                                    fields.push(field.clone());
                                    current_places.insert(PlaceId::new(tcx, *fp));
                                }
                            }
                        }
                    }
                    if fields.is_empty() {
                        current_places.insert(PlaceId::local(*local));
                        current.insert(n);
                    } else { current.extend(fields); }
                }
            }
        }
        if let Some(direct) = l.direct_holder.as_ref().filter(|_| point.is_none()) {
            if let Some(label) = holder_label(direct).filter(|label| st.locals.get(label) == Some(&Some(direct.local))) {
                if st.state.get(&label) == Some(&Init::Own) && reborrows.get(&l.loan).is_some_and(|children|
                    children.iter().any(|(child, through)| through == direct && live.contains_key(child))) {
                    current.insert(label);
                    current_places.insert(direct.clone());
                }
            }
        }
        if current_places.iter().any(|p| stale(p.local)) {
            current_places.retain(|p| !stale(p.local));
            current.retain(|n| st.locals.get(n.split(['.', '[']).next().unwrap_or(n)).copied().flatten().is_none_or(|local| !stale(local)));
            for k in &keepers {
                let Some(n) = cx.names.locals.get(k) else { continue };
                if st.locals.get(n) != Some(&Some(*k)) || st.state.get(n) != Some(&Init::Own) { continue; }
                current.insert(n.clone());
                current_places.insert(PlaceId::local(*k));
            }
        }
        // A two-phase `&mut` before its activation only reserves the
        // place: it can still be read. Activated on some path to here
        // (its activation reaches the row's exit) is activated.
        // (Strictly before the row's first effect for the state where
        // the next row starts; and not across the reservation itself:
        // a loop's next call reserves anew, after the last activation.)
        let reservation = bwf.borrow_set.location_map().get_index(l.loan).map(|(loc, _)| *loc);
        let reached = |a: Location| {
            exits.iter().any(|e| {
                let res_between = |from: usize, to: usize, bb| reservation.is_some_and(|r| r.block == bb && from < r.statement_index && r.statement_index <= to);
                if a.block == e.block && (a.statement_index < e.statement_index || (after && a.statement_index == e.statement_index)) {
                    return !res_between(a.statement_index, e.statement_index, a.block);
                }
                let mut seen = BTreeSet::new();
                let mut work: Vec<_> = crate::facts::graph::borrow_edges(body.basic_blocks[a.block].terminator()).collect();
                while let Some(bb) = work.pop() {
                    let res_here = reservation.filter(|r| r.block == bb);
                    if bb == e.block && res_here.is_none_or(|r| e.statement_index < r.statement_index || (!after && e.statement_index == r.statement_index)) {
                        return true;
                    }
                    if res_here.is_some() {
                        continue;
                    }
                    if seen.insert(bb) {
                        work.extend(crate::facts::graph::borrow_edges(body.basic_blocks[bb].terminator()));
                    }
                }
                false
            })
        };
        let kind = match l.kind {
            FactBorrowKind::Shared => LentKind::Shared,
            FactBorrowKind::Unique => LentKind::Unique,
            FactBorrowKind::Mut if l.two_phase && activation.get(&l.loan).is_none_or(|a| !reached(*a)) => LentKind::Reserved,
            FactBorrowKind::Mut => LentKind::Mut,
        };
        for key in synthetic_lenders.get(&l.loan).into_iter().flatten() {
            if let Some(cell) = st.synthetic.get_mut(key).filter(|cell| cell.init.has_value()) {
                cell.lent.push(Lent { loan: l.loan, kind, holder: holder.clone(), holder_place: holder_place.clone(), ..Default::default() });
            }
        }
        for place in &l.columns {
            let Some((_, _, c)) = columns.iter().chain(synth).find(|(_, p, _)| PlaceId::new(tcx, *p) == *place) else { continue };
            if st.locals.get(c).is_some_and(|local| *local != Some(place.local)) { continue; }
            // Only columns that hold a value can be lent.
            if matches!(st.state.get(c), Some(&Init::Own | &Init::Partly | &Init::Maybe)) {
                st.lent.entry(c.clone()).or_default().push(Lent { loan: l.loan, kind, holder: holder.clone(), holder_place: holder_place.clone(), iterator, iterator_handoff, current: current.clone(), current_places: current_places.clone(), ..Default::default() });
                for (slot, name, kind) in reference_slots {
                    if *name != c || st.locals.get(c) != Some(&Some(slot.local)) { continue; }
                    if matches!(l.reference_targets.get(&PlaceId::new(tcx, *slot)), Some(ReferenceTarget::Part)) {
                        if let Some(lent) = st.lent.get_mut(c).and_then(|v| v.last_mut()).filter(|x| x.loan == l.loan) {
                            lent.referent_part = true;
                        }
                    }
                    match l.reference_targets.get(&PlaceId::new(tcx, *slot)) {
                        Some(ReferenceTarget::Binding | ReferenceTarget::Ancestor) if kind.mutable => {
                            st.lent_references.insert(c.clone());
                        }
                        Some(ReferenceTarget::Referent | ReferenceTarget::NestedReferent
                            | ReferenceTarget::VariantPayload | ReferenceTarget::Part) if l.issue.is_some() => {
                            let issue = l.issue.unwrap();
                            let source = reborrow_slots.get(&issue).copied().unwrap_or(*slot);
                            let (original, replaced) = replaced_since(source, issue, exits, after, imaginary, edge_to.map(|to| to.block));
                            if replaced {
                                let replacements = if original {
                                    &mut st.maybe_replaced_references
                                } else {
                                    &mut st.replaced_references
                                };
                                replacements.insert((c.clone(), l.loan));
                            }
                            // The loan of the referent can outlive direct
                            // use of its source. Keep the source's
                            // restriction only for the same generation.
                            if kind.mutable && !replaced && direct_slots.get(&(slot.local, name.as_str())) == Some(slot) {
                                st.lent_references.insert(c.clone());
                            }
                        }
                        _ => {}
                    }
                }
            }
        }
        // A lender that is no column (`*r` reborrowed through `r`,
        // `v[_]`): listed under its own name too (not a temporary).
        if !l.lender_place.as_ref().is_some_and(|p| l.columns.contains(p)) && l.source == LoanSource::Borrow {
            st.lent.entry(l.lender.clone()).or_default().push(Lent { loan: l.loan, kind, holder: holder.clone(), holder_place: holder_place.clone(), iterator, iterator_handoff, current: current.clone(), current_places: current_places.clone(), ..Default::default() });
        }
    }

        let _ = &mut flow;
        work.boundaries = boundaries;
        work.live = live;
    }

    /// Stage 7b3: computes Polonius-backed `st.holds`, `st.option_holds`, `st.drop_holder`
    /// explanations, and field-level reference holds at the boundary.
    fn eval_polonius_holders(
        &mut self,
        work: &mut StateWork,
        exits: &[Location],
        after: bool,
        imaginary: bool,
        adjacent: Option<&BTreeMap<Location, Location>>,
        point: Option<SegmentPoint>,
    ) {
        let env = self.env;
        let bwf = env.bwf;
        let body = env.body;
        let cx = env.cx;
        let runs = env.runs;
        let move_data = env.move_data;
        let table = bwf.location_table.as_ref();
        let base = self.pol_data.base;
        let pol = &self.pol_data.pol;
        let spol = &self.pol_data.spol;
        let origins_of = &self.pol_data.origins_of;
        let loans = &self.loans_data.loans;
        let reference_fields = &self.loans_data.reference_fields;
        let caller_reborrows = &self.lookups.caller_reborrows;
        let option_borrows = &self.lookups.option_borrows;
        let option_refs = &self.lookups.option_refs;
        let option_fields = &self.lookups.option_fields;
        let drop_holders_at_reassign = &self.lookups.drop_holders_at_reassign;
        let untracked_at = |p: Point| self.pol_data.untracked_at(&self.loans_data.unused, p);
        let may_skip = |locations: &[Location], after: bool, ids: &BTreeSet<usize>, imaginary: bool, released: &dyn Fn(Location, bool) -> bool| {
            self.lookups.may_skip(env, locations, after, ids, imaginary, released)
        };
        let storage = &mut self.cursors.storage;
        let active = &mut work.active;
        let mut declared = |local: Local| *active.entry(local).or_insert_with(|| {
            exits.iter().any(|e| {
                if after { storage.seek_after_primary_effect(*e); } else { storage.seek_before_primary_effect(*e); }
                storage.get().contains(local)
            })
        });
        let st = &mut work.st;
        let edge_to = work.edge_to;
        let boundaries = &work.boundaries;
        let live = &work.live;
        let _ = (boundaries, cx, move_data, imaginary, may_skip, pol, spol, adjacent, point, &mut declared);
    // What each variable's references hold where the next row of the
    // same path starts, as the borrow checker counts it: the loans its
    // origins contain both at the last point of the row's path and at
    // the first point of the next row. The first keeps out loans a
    // join below brings in from another arm (Polonius merges them at
    // the join's first point); the second, loans of a reference no
    // later row uses (its origin is dead there). Where the path leaves
    // the function on the row, its last point alone. Only a variable
    // that holds a value: a moved-out or unassigned one holds nothing.
    // (A superset of what it points to when it runs: a field
    // overwrite, `h.r = &b`, doesn't take `a`'s loan out of `h`'s
    // origin, and a copy made before it, `let old = h.r`, gets `b`'s
    // too; rustc rejects a write to either while they are live.)
    if let Some(t) = table {
        let caller_reborrow_live = |point, caller, children: &[usize]| {
            let untracked = untracked_at(point);
            untracked.contains(&BorrowIndex::from_usize(caller)) && children.iter().any(|&child| {
                let id = BorrowIndex::from_usize(child);
                if child >= base {
                    untracked.contains(&id)
                } else {
                    pol.as_ref().is_some_and(|data| data.loans_in_scope_at(point).contains(&id))
                }
            })
        };
        let known: BTreeSet<usize> = loans.iter().map(|l| l.loan).collect();
        let mut holds: BTreeMap<String, BTreeSet<usize>> = BTreeMap::new();
        let mut field_holds: BTreeMap<String, BTreeSet<usize>> = BTreeMap::new();
        let mut reassignment_holds = BTreeMap::<_, BTreeMap<_, usize>>::new();
        let mut legs_checked = 0;
        let mut option_holds: BTreeMap<String, BTreeSet<usize>> = BTreeMap::new();
        // A block more than one way of code that runs comes into (a
        // join).
        let preds = crate::facts::graph::Inputs(body);
        let is_join = |bb: rustc_middle::mir::BasicBlock| {
            preds[bb]
                .iter()
                .filter(|p| !body.basic_blocks[**p].is_cleanup && crate::facts::graph::executes(body, **p, bb))
                .count()
                > 1
        };
        let lmap = bwf.borrow_set.location_map();
        for e in exits {
            let line = cx.row_of(*e);
            // Each way the path leaves the row: its last point on the
            // row and, unless it ends there (a return), the next row's
            // first point and that row. MIR's jumps that carry the
            // branch's own span stay on the row (a skipped `if`'s
            // goto). A join on the row (after one-line arms, `if c { r
            // = &x; } else { r = &y; }`) merges the arms' loans: the
            // path's own are read just before it (`frozen`).
            let mut legs: Vec<(Point, bool, Option<(Point, usize)>)> = Vec::new();
            // Loans taken on the row after such a join (on every way
            // through it).
            let mut after_join: BTreeSet<usize> = BTreeSet::new();
            let mut seen: BTreeSet<Location> = BTreeSet::new();
            let mut work: Vec<(Location, Option<Point>)> = Vec::new();
            if let Some(next) = adjacent {
                legs.push((t.mid_index(*e), false, Some((t.start_index(next[e]), cx.row_of(next[e])))));
            } else if after && point.is_some() {
                legs.push((t.mid_index(*e), false, edge_to.map(|to| (t.start_index(to), cx.row_of(to)))));
            } else if after {
                work.push((*e, None));
            } else {
                // The snapshot is at entry, before this row can issue
                // any loans or assign a new holder.
                legs.push((t.start_index(*e), false, None));
            }
            while let Some((l, frozen)) = work.pop() {
                if !seen.insert(l) {
                    continue;
                }
                if frozen.is_some() {
                    if let Some(i) = lmap.get_index_of(&l) {
                        after_join.insert(i);
                    }
                }
                let last = frozen.unwrap_or_else(|| t.mid_index(l));
                let next = cx.r.real_succs(l);
                if next.is_empty() {
                    legs.push((last, frozen.is_some(), None));
                }
                for s in next {
                    match cx.rows.row.get(&s) {
                        Some(r) if *r != line => legs.push((last, frozen.is_some(), Some((t.start_index(s), *r)))),
                        _ => {
                            let f = frozen.or_else(|| (s.statement_index == 0 && is_join(s.block)).then(|| t.mid_index(l)));
                            work.push((s, f));
                        }
                    }
                }
            }
            // Only the way on to the next row of the same path (rule
            // 3): not a branch's skip, a `?`'s or `break`'s jump, or a
            // loop head's way out, further down.
            if let Some(n) = legs.iter().filter_map(|(_, _, nx)| nx.map(|(_, r)| r)).filter(|r| *r > line).min() {
                legs.retain(|(_, _, nx)| nx.is_some_and(|(_, r)| r == n));
            }
            for (last, frozen, nx) in legs {
                legs_checked += 1;
                // A derived loan can survive in a call argument
                // without being live in the parameter's own origin.
                // Use the same outgoing points as for its holders.
                for (local, caller, children) in caller_reborrows {
                    if caller_reborrow_live(last, *caller, children)
                        && nx.is_none_or(|(next, _)| caller_reborrow_live(next, *caller, children))
                    {
                        st.caller_reborrow.insert(*local);
                    }
                }
                for (o, untracked) in [(pol.as_deref(), false), (spol.as_ref(), true)] {
                    let Some(o) = o else { continue };
                    // (Each run's own loans: the untracked run's
                    // placeholders share ids with tracked ones.)
                    let ours = |l: &usize| (*l >= base) == untracked && known.contains(l);
                    let at = |p: Point, os: &[Origin]| -> BTreeSet<usize> {
                        o.origin_contains_loan_at.get(&p).map_or_else(BTreeSet::new, |m| {
                            os.iter().filter_map(|o| m.get(o)).flatten().map(|l| l.index()).filter(ours).collect()
                        })
                    };
                    // Past a join on the row, what the variable gets
                    // there comes from any value the path had before
                    // it (`let r = if c { &x } else { &y };` assigns a
                    // temporary in each arm), or a loan taken after it.
                    let before_join: BTreeSet<usize> = if frozen {
                        o.origin_contains_loan_at
                            .get(&last)
                            .map(|m| m.values().flatten().map(|l| l.index()).filter(ours).collect::<BTreeSet<usize>>())
                            .unwrap_or_default()
                            .into_iter()
                            .chain(after_join.iter().copied().filter(|l| !untracked && ours(l)))
                            .collect()
                    } else {
                        BTreeSet::new()
                    };
                    let held_between = |os: &[Origin]| {
                        let mut held = if frozen { before_join.clone() } else { at(last, os) };
                        if let Some((first, _)) = nx {
                            let there = at(first, os);
                            held.retain(|l| there.contains(l));
                        } else if frozen {
                            held.retain(|l| at(last, os).contains(l));
                        }
                        held
                    };
                    for (local, os) in origins_of {
                        let name = &cx.names.locals[local];
                        if declared(*local) && matches!(st.state.get(name), Some(&Init::Own | &Init::Partly)) {
                            let held = held_between(os);
                            if !held.is_empty() {
                                holds.entry(name.clone()).or_default().extend(held);
                            }
                        }
                    }
                    for &(local, name, ref origins) in reference_fields {
                        if st.locals.get(name) != Some(&Some(local)) || st.state.get(name) != Some(&Init::Own)
                        {
                            continue;
                        }
                        let held = held_between(origins);
                        if !held.is_empty() {
                            field_holds.entry(name.clone()).or_default().extend(held);
                        }
                    }
                    for &(local, name, ref origins, ref loans) in drop_holders_at_reassign {
                        if untracked || !runs.contains(&e.block) || st.locals.get(name) != Some(&Some(local))
                            || st.state.get(name) != Some(&Init::Own) { continue; }
                        let mut held = at(last, origins);
                        if let Some((first, _)) = nx {
                            let there = at(first, origins);
                            held.retain(|loan| there.contains(loan));
                        }
                        for &loan in held.intersection(loans) {
                            *reassignment_holds.entry(loan).or_default().entry(name).or_default() += 1;
                        }
                    }
                    let active_option = |local: Local, name: &str| {
                        matches!(st.holder_types.get(name), Some(HolderType::OptionRef { local: i, .. }) if *i == local.index())
                            && st.state.get(name) == Some(&Init::Own)
                    };
                    for &(local, name, origin) in option_fields {
                        if active_option(local, name) {
                            option_holds.entry(name.clone()).or_default().extend(held_between(&[origin]));
                        }
                    }
                    // A reference to the whole Option can keep its
                    // contents alive after the Option's own origin dies.
                    // The outer origin identifies that borrow. The inner
                    // origin tracks the contents, limited to what this
                    // exact borrow could see when it was taken.
                    for &(id, loc, local, name, origin) in option_borrows {
                        if !active_option(local, name) || !live.contains_key(&id) { continue; }
                        let initial = at(t.start_index(loc), &[origin]);
                        if initial.is_empty() { continue; }
                        let Some(tracked) = &pol else { continue };
                        let via = |p, outer| tracked.origin_contains_loan_at.get(&p)
                            .and_then(|m| m.get(&outer))
                            .is_some_and(|ls| ls.contains(&BorrowIndex::from_usize(id)));
                        for &(borrower, outer, inner) in option_refs {
                            if declared(borrower) && via(last, outer) && nx.is_none_or(|(p, _)| via(p, outer)) {
                                option_holds.entry(name.clone()).or_default()
                                    .extend(held_between(&[inner]).intersection(&initial).copied());
                            }
                        }
                    }
                }
            }
        }
        st.holds = holds.into_iter().map(|(k, v)| (k, v.into_iter().collect())).collect();
        st.field_holds = field_holds.into();
        st.option_holds = option_holds.into_iter().map(|(k, v)| (k, v.into_iter().collect())).collect();
        let mut explanations = BTreeMap::new();
        for (loan, holders) in reassignment_holds {
            let Some((&name, &legs)) = holders.first_key_value().filter(|_| holders.len() == 1) else { continue; };
            let id = BorrowIndex::from_usize(loan);
            // A path may have issued the loan and released it before
            // joining a path that still holds it.
            let released = |loc, after| {
                let point = if after { t.mid_index(loc) } else { t.start_index(loc) };
                pol.as_ref().is_some_and(|pol| !pol.loans_in_scope_at(point).contains(&id))
            };
            let some_paths = legs < legs_checked || may_skip(exits, after, &BTreeSet::from([loan]), imaginary, &released);
            explanations.insert(loan, DropLoanHolder { name: name.clone(), some_paths });
        }
        for loan in st.lent.values_mut().flatten() {
            loan.drop_holder = explanations.get(&loan.loan).cloned();
        }
    }

    }

    /// Stage 7b4: traces direct/projected slot origins, attaches `ManuallyDrop::take`
    /// extraction states, records fieldless carriers and synthetic holds, and marks reference liveness.
    fn finalize_state_cells(
        &mut self,
        work: &mut StateWork,
        exits: &[Location],
        after: bool,
        imaginary: bool,
        point: Option<SegmentPoint>,
    ) {
        let env = self.env;
        let tcx = env.tcx;
        let bwf = env.bwf;
        let body = env.body;
        let table = bwf.location_table.as_ref();
        let columns = &self.cols.columns;
        let column_info = &self.cols.column_info;
        let synth = &self.cols.synth;
        let loans = &self.loans_data.loans;
        let reference_slots = &self.loans_data.reference_slots;
        let stores = self.stores;
        let direct = self.direct;
        let published = &self.holders_data.published;
        let array_offsets = &self.holders_data.array_offsets;
        let synthetic_places = &self.events_data.synthetic_places;
        let address_taken = &self.lookups.address_taken;
        let direct_slots = &self.lookups.direct_slots;
        let returned_arguments = &self.lookups.returned_arguments;
        let manually_taken = &self.lookups.manually_taken;
        let unchanged_arguments = &self.lookups.unchanged_arguments;
        let held_in = |os: &[Origin], p: Point| self.pol_data.held_in(os, p);
        let taken_at = |loan: usize| self.pol_data.taken_at(env, loan);
        let may_skip = |locations: &[Location], after: bool, ids: &BTreeSet<usize>, imaginary: bool, released: &dyn Fn(Location, bool) -> bool| {
            self.lookups.may_skip(env, locations, after, ids, imaginary, released)
        };
        let liveness = &mut self.caches.liveness;
        let value_types = &mut self.caches.value_types;
        let mut st = &mut work.st;
        let edge_to = work.edge_to;
        let boundaries = &work.boundaries;
        let rt_exits = work.rt_exits.as_slice();
        let _ = (stores, array_offsets, taken_at, rt_exits, column_info, address_taken, unchanged_arguments, boundaries, point);
    // Borrowck origins can retain a loan across an overwrite or a
    // call. For projected slots and call results, trace the value
    // back to its issuance before naming an exact holder.
    let mut slot_issues = BTreeMap::new();
    for loan in st.lent.values_mut().flatten() {
        let Some(info) = loans.iter().find(|info| info.loan == loan.loan) else { continue };
        for name in &loan.current {
            let Some(&Some(local)) = st.locals.get(name) else { continue };
            let Some(&slot) = direct_slots.get(&(local, name.as_str())) else { continue };
            if slot.projection.is_empty() && returned_arguments.is_empty() { continue; }
            let origin = *slot_issues.entry((local, name.as_str())).or_insert_with(|| {
                let mut found = exits.iter().map(|at| {
                    // The index marks the first instruction outside
                    // the backward slice, including a completed store.
                    let end = at.statement_index + usize::from(after && *at != body.terminator_loc(at.block));
                    crate::facts::call_wording::reaching_borrow(tcx, body, Location { statement_index: end, ..*at }, slot, &address_taken,
                        |def| returned_arguments.get(&def).copied().flatten())
                });
                let first = found.next()??;
                found.all(|other| other == Some(first)).then_some(first)
            });
            if let Some((_, forwarded)) = origin.filter(|(issue, _)| Some(*issue) == taken_at(loan.loan)) {
                if !slot.projection.is_empty() {
                    st.holder_sources.entry(name.clone()).or_default().insert(info.loan);
                }
                if forwarded { loan.forwarded_to.insert(PlaceId::new(tcx, slot)); }
            }
        }
    }
    for (_, place, name) in columns.iter().chain(synth) {
        if st.locals.get(name) != Some(&Some(place.local)) { continue; }
        let ty = place.ty(body, tcx).ty;
        let value_type = *value_types.entry(ty).or_insert_with(|| crate::facts::semantics::ValueType::of(tcx, body.typing_env(tcx), ty));
        st.value_types.insert(name.clone(), value_type);
        if st.state.get(name) != Some(&Init::Own) { continue; }
        let restrictions = st.holder_sources.get(name).into_iter().flatten().copied()
            .chain(st.holds.get(name).into_iter().flatten().copied())
            .chain(st.option_holds.get(name).into_iter().flatten().copied())
            .chain(st.field_holds.get(name).into_iter().flatten().copied()).collect();
        let occupancy = direct.occupancy(&boundaries, *place, &array_offsets, restrictions);
        st.occupancy.insert(name.clone(), occupancy);
    }
    // Use the same point's live holder origins. In particular, an
    // initialized local with a dead origin can remain in Lent::current.
    for (name, restrictions) in &st.lent {
        if !st.reference_types.contains_key(name) { continue; }
        for loan in restrictions {
            st.reference_carriers.entry(loan.loan).or_insert_with(|| {
                let mut carriers: BTreeSet<String> = if point.is_some() {
                    loan.current.clone()
                } else {
                    st.holds.iter().filter(|(_, ls)|
                        ls.contains(&loan.loan)).map(|(h, _)| h.clone()).collect()
                };
                // For shared direct references, the origin at this
                // boundary can be live through a later use of an inner
                // projection. Keep that direct carrier if no other
                // origin supplies it. A mutable origin can outlive the
                // reference that first carried it.
                if carriers.is_empty() && loan.kind == LentKind::Shared && loan.current.len() == 1 {
                    carriers.extend(loan.current.iter().cloned());
                }
                // A live projection is a more precise carrier than the
                // corresponding aggregate local.
                for field in &loan.current {
                    if let Some(column) = column_info.iter().find(|col| col.name == *field && col.parent.is_some()) {
                        carriers.remove(&column.root);
                        carriers.insert(field.clone());
                    }
                }
                if taken_at(loan.loan).is_some() {
                    carriers.retain(|name| st.locals.get(name).copied().flatten()
                        .is_none_or(|local| !unchanged_arguments.contains(&local)));
                }
                carriers
            });
        }
    }
    for take in manually_taken {
        if st.state.get(&take.column) != Some(&Init::Own) { continue; }
        let mut paths = ExtractionPaths::default();
        for &loc in rt_exits {
            if let Some(status) = take.boundaries.get(&(loc, after)) {
                paths.join(*status);
            }
        }
        if paths.taken {
            st.manually_taken.insert(take.column.clone(), Extraction { inner: take.inner.clone(), maybe: paths.intact });
        }
    }
    let mut fieldless_carriers = BTreeMap::new();
    for (name, loans) in &st.lent {
        let exclusive = loans.iter().any(|l| l.kind.is_exclusive());
        let ids = loans.iter().filter(|l| l.kind.is_exclusive() == exclusive).map(|l| l.loan).collect();
        // A shared loan can be taken before the branch, yet only a
        // payload on some paths can use it after the join.
        let fieldless = (st.reference_types.contains_key(name))
            .then(|| match loans.as_slice() {
                [loan] if loan.kind == LentKind::Shared => st.reference_carriers.get(&loan.loan),
                _ => None,
            }).flatten()
            .and_then(|names| names.first().filter(|_| names.len() == 1))
            .and_then(|name| st.locals.get(name).copied().flatten())
            .is_some_and(|local| *fieldless_carriers.entry(local).or_insert_with(|| {
                exits.iter().any(|&at| {
                    let at = if after && at != body.terminator_loc(at.block) { at.successor_within_block() } else { at };
                    stores.has_fieldless_variant(at, local)
                })
            }));
        if fieldless || may_skip(exits, after, &ids, imaginary, &|_, _| false) {
            st.may_lend.insert(name.clone());
        } else if loans.iter().all(|l| l.kind == LentKind::Shared)
            && ids.iter().all(|&id| id < bwf.borrow_set.location_map().len())
        {
            // Issuance dominates the observation, but an incoming path can
            // have ended every shared loan (e.g. a holder repointed on one
            // loop iteration). Walk back only to issuance, checking the same
            // borrowck cursor as eval_live_loans. An overlapping loan that
            // remains live still restricts the place on that path.
            let inscope = &mut self.cursors.inscope;
            let released = |loc, inclusive| {
                if inclusive { inscope.seek_after_primary_effect(loc); }
                else { inscope.seek_before_primary_effect(loc); }
                ids.iter().all(|&id| !inscope.get().contains(BorrowIndex::from_usize(id)))
            };
            if self.lookups.may_skip(env, exits, after, &ids, imaginary, released) {
                st.lend_ended.insert(name.clone());
            }
        }
    }
    for (key, cell) in st.synthetic.iter_mut() {
        if !cell.lent.is_empty() {
            let exclusive = cell.lent.iter().any(|l| l.kind.is_exclusive());
            let ids = cell.lent.iter().filter(|l| l.kind.is_exclusive() == exclusive)
                .map(|l| l.loan).collect();
            cell.may_lend = may_skip(exits, after, &ids, imaginary, &|_, _| false);
        }
        if let Some(t) = table.filter(|_| cell.init.has_value()) {
            let place = synthetic_places[key];
            let origins = regions_of(decl_place_ty(tcx, body, place));
            let next = edge_to.map(|to| held_in(&origins, t.start_index(to)));
            for &at in exits {
                let held = held_in(&origins, if after { t.mid_index(at) } else { t.start_index(at) });
                cell.holds.extend(held.intersection(&published)
                    .filter(|id| next.as_ref().is_none_or(|next| next.contains(id))));
            }
        }
    }
    // A backward cursor positioned on Call sees the old destination.
    // On a normal return we need the successor's input even when two
    // alternative calls share that successor.
    let read_edge = edge_to.or_else(|| match exits {
        [at] if after && *at == body.terminator_loc(at.block) =>
            match body[at.block].terminator().kind {
                TerminatorKind::Call { target: Some(to), .. } => Some(to.start_location()),
                _ => None,
            },
        _ => None,
    });
    liveness.mark(&mut st, &reference_slots, exits, after, read_edge);

        let _ = &mut st;
    }
}
