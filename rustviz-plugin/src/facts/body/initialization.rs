//! Occupancy of a move path on the borrow-check or drop-elaboration
//! graph. A successful return has its own edge transfer, after the
//! primary terminator effect. Ask each of rustc's analyses to apply it.
//! In particular the operand may be moved even when the call unwinds.
use super::*;
use rustc_middle::mir::{CallReturnPlaces, TerminatorEdges};

pub(super) struct Cut<'a, 'tcx> {
    at: Location,
    after: bool,
    returned: Option<CallReturnPlaces<'a, 'tcx>>,
}

impl<'a, 'tcx> Cut<'a, 'tcx> {
    pub(super) fn new(body: &'a Body<'tcx>, at: Location, after: bool, unwind: bool) -> Self {
        let returned = if after && !unwind && at == body.terminator_loc(at.block) {
            match body[at.block].terminator().edges() {
                TerminatorEdges::AssignOnReturn { return_, place, .. } if !return_.is_empty() => {
                    Some(place)
                }
                _ => None,
            }
        } else {
            None
        };
        Self {
            at,
            after,
            returned,
        }
    }

    pub(super) fn finish<A: Analysis<'tcx>>(&self, analysis: &A, state: &mut A::Domain) {
        if let Some(places) = self.returned {
            analysis.apply_call_return_effect(state, self.at.block, places);
        }
    }

    fn seek<A: Analysis<'tcx>>(&self, cursor: &mut ResultsCursor<'_, 'tcx, A>) {
        if self.after {
            cursor.seek_after_primary_effect(self.at);
            if self.returned.is_some() {
                cursor.apply_custom_effect(|a, state| self.finish(a, state));
            }
        } else {
            cursor.seek_before_primary_effect(self.at);
        }
    }
}

pub(super) struct Flow<'a, 'mir: 'a, 'tcx> {
    /// Sampling an unwind edge includes operand moves and excludes the call result.
    pub(super) unwind_from: Option<Location>,
    history: std::cell::OnceCell<history::History<'a, 'tcx>>,
    tcx: TyCtxt<'tcx>,
    pub(super) body: &'mir Body<'tcx>,
    pub(super) md: &'a MoveData<'tcx>,
    init: ResultsCursor<'mir, 'tcx, MaybeInitializedPlaces<'a, 'tcx>>,
    uninit: ResultsCursor<'mir, 'tcx, MaybeUninitializedPlaces<'a, 'tcx>>,
    ever: ResultsCursor<'mir, 'tcx, EverInitializedPlaces<'a, 'tcx>>,
}

/// Raw init state of one move path over a set of locations.
pub(super) struct InitState {
    pub(super) may_init: bool,
    pub(super) part_may_init: bool,
    pub(super) may_uninit: bool,
    pub(super) ever_init: bool,
    /// Descendant paths that are maybe-uninit / definitely uninit.
    pub(super) sub_maybe: Vec<MovePathIndex>,
    pub(super) sub_moved: Vec<MovePathIndex>,
    /// The path is a Box whose payload (`*b`) was moved out (`let x =
    /// *b;`): `b` is partly moved (its allocation is still owned and
    /// freed at its scope end; nothing in it can be used).
    pub(super) payload_moved: bool,
    pub(super) payload_maybe: bool,
}

impl InitState {
    pub(super) fn availability(&self) -> Availability {
        match (self.may_init, self.may_uninit) {
            (false, _) => Availability::Empty,
            (true, true) => Availability::Conditional,
            (true, false) if self.sub_maybe.is_empty() && self.sub_moved.is_empty() => {
                Availability::Whole
            }
            (true, false) => Availability::Partial,
        }
    }

    pub(super) fn history(&self) -> Init {
        match self.availability() {
            Availability::Whole => Init::Own,
            Availability::Partial => Init::Partly,
            Availability::Conditional => Init::Maybe,
            Availability::Empty if self.ever_init => Init::Moved,
            Availability::Empty => Init::Unassigned,
        }
    }
}

impl<'a, 'mir: 'a, 'tcx> Flow<'a, 'mir, 'tcx> {
    // Hold the explanation dataflow with its move data. Pure
    // initialization queries (e.g. nested scope tests) never build it.
    fn history(&self) -> &history::History<'a, 'tcx> {
        self.history
            .get_or_init(|| history::History::new(self.tcx, self.body, self.md))
    }
    pub(super) fn reached(&self, bb: BasicBlock) -> bool {
        self.history().reached(bb)
    }
    pub(super) fn causes(&self, at: Location, after: bool) -> history::Causes {
        self.history().at(at, after, self.unwind_from.is_some())
    }
    pub(super) fn row_causes(&self, exits: &[Location], after: bool) -> history::Causes {
        self.history()
            .over(exits, after, self.unwind_from.is_some())
    }

    pub(super) fn checked(
        tcx: TyCtxt<'tcx>,
        body: &'mir Body<'tcx>,
        md: &'a MoveData<'tcx>,
    ) -> Self {
        Self {
            body,
            md,
            unwind_from: None,
            tcx,
            history: Default::default(),
            init: MaybeInitializedPlaces::new(tcx, body, md)
                .iterate_to_fixpoint(tcx, body, None)
                .into_results_cursor(body),
            uninit: MaybeUninitializedPlaces::new(tcx, body, md)
                .iterate_to_fixpoint(tcx, body, None)
                .into_results_cursor(body),
            ever: EverInitializedPlaces::new(body, md)
                .iterate_to_fixpoint(tcx, body, None)
                .into_results_cursor(body),
        }
    }

    // Only the destruction query gets variant-sensitive options. It
    // also uses the body with the executable switch successors.
    pub(super) fn runtime(
        tcx: TyCtxt<'tcx>,
        body: &'mir Body<'tcx>,
        md: &'a MoveData<'tcx>,
    ) -> Self {
        // Use ElaborateDrops' two-pass treatment of unwinding.
        // An empty drop cannot unwind. Feeding its state to the
        // cleanup ladder can invent a moved or a live predecessor.
        let mut init = MaybeInitializedPlaces::new(tcx, body, md)
            .exclude_inactive_in_otherwise()
            .skipping_unreachable_unwind()
            .iterate_to_fixpoint(tcx, body, None)
            .into_results_cursor(body);
        let mut dead = rustc_index::bit_set::DenseBitSet::new_empty(body.basic_blocks.len());
        for (bb, data) in rustc_middle::mir::traversal::preorder(body) {
            let TerminatorKind::Drop {
                place,
                unwind: UnwindAction::Cleanup(_),
                ..
            } = data.terminator().kind
            else {
                continue;
            };
            init.seek_before_primary_effect(body.terminator_loc(bb));
            if init.analysis().is_unwind_dead(place, init.get()) {
                dead.insert(bb);
            }
        }
        Self {
            body,
            md,
            unwind_from: None,
            tcx,
            history: Default::default(),
            init,
            uninit: MaybeUninitializedPlaces::new(tcx, body, md)
                .mark_inactive_variants_as_uninit()
                .include_inactive_in_otherwise()
                .skipping_unreachable_unwind(dead)
                .iterate_to_fixpoint(tcx, body, None)
                .into_results_cursor(body),
            ever: EverInitializedPlaces::new(body, md)
                .iterate_to_fixpoint(tcx, body, None)
                .into_results_cursor(body),
        }
    }

    pub(super) fn state(
        &mut self,
        locs: &[Location],
        after: bool,
        mpi: MovePathIndex,
    ) -> InitState {
        let anc = ancestors(self.md, mpi);
        let desc = descendants(self.md, mpi);
        let mut s = InitState {
            may_init: false,
            part_may_init: false,
            may_uninit: false,
            ever_init: false,
            sub_maybe: Vec::new(),
            sub_moved: Vec::new(),
            payload_moved: false,
            payload_maybe: false,
        };
        let mut sub_init: BTreeSet<MovePathIndex> = BTreeSet::new();
        let mut sub_uninit: BTreeSet<MovePathIndex> = BTreeSet::new();
        for &l in locs {
            let cut = Cut::new(self.body, l, after, self.unwind_from.is_some());
            cut.seek(&mut self.init);
            cut.seek(&mut self.uninit);
            cut.seek(&mut self.ever);
            s.may_init |= self.init.get().contains(mpi);
            s.may_uninit |= self.uninit.get().contains(mpi);
            for d in desc.iter().skip(1) {
                if self.uninit.get().contains(*d) {
                    sub_uninit.insert(*d);
                }
                if self.init.get().contains(*d) {
                    sub_init.insert(*d);
                }
            }
            // rustc indexes each Init by its MovePath, including
            // arguments. Probe those indices in the current cut's
            // EverInitializedPlaces. Both lists start with mpi.
            if !s.ever_init {
                s.ever_init = anc.iter().chain(desc.iter().skip(1)).any(|&path|
                    self.md.init_path_map[path].iter().any(|&init| self.ever.get().contains(init)));
            }
        }
        s.part_may_init = !sub_init.is_empty();
        for d in sub_uninit {
            let payload = self.md.move_paths[d].parent == Some(mpi)
                && self.md.move_paths[d].place.projection.last() == Some(&ProjectionElem::Deref);
            if sub_init.contains(&d) {
                s.payload_maybe |= payload;
                s.sub_maybe.push(d)
            } else {
                s.payload_moved |= payload;
                s.sub_moved.push(d)
            }
        }
        s
    }
}

/// Test seam for the differential. Sample the actual runtime flow,
/// including shared cleanup ladders. Only built under RV3_FACT_MAP.
pub(crate) fn drop_input<'tcx>(
    tcx: TyCtxt<'tcx>,
    body: &Body<'tcx>,
    md: &MoveData<'tcx>,
    mut check: impl FnMut(Location, Vec<MovePathIndex>, Vec<MovePathIndex>),
) {
    let mut flow = Flow::runtime(tcx, body, md);
    for (bb, data) in rustc_middle::mir::traversal::preorder(body) {
        if matches!(data.terminator().kind, TerminatorKind::Drop { .. }) {
            let at = body.terminator_loc(bb);
            let cut = Cut::new(body, at, false, false);
            cut.seek(&mut flow.init);
            cut.seek(&mut flow.uninit);
            check(
                at,
                md.move_paths
                    .indices()
                    .filter(|&k| flow.init.get().contains(k))
                    .collect(),
                flow.uninit.get().iter().collect(),
            );
        }
    }
}
