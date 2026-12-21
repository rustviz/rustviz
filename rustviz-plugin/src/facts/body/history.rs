//! Causes of an empty place. Rustc's MaybeInitializedPlaces and
//! MaybeUninitializedPlaces determine availability. Neither identifies
//! the cause on an individual path. Preserve the two possible histories
//! separately using the same MoveData and the compiler's fixed point.
//! Do not infer a move from a Drop or StorageDead deinitialization.
use super::*;
use rustc_middle::mir::{CallReturnPlaces, Statement, Terminator, TerminatorEdges};
use rustc_mir_dataflow::{
    drop_flag_effects_for_location, on_lookup_result_bits, DropFlagState, JoinSemiLattice, Results,
};

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub(super) struct Causes {
    reached: bool,
    pub(super) moved: BTreeSet<MovePathIndex>,
    pub(super) unassigned: BTreeSet<MovePathIndex>,
}

impl<C> rustc_mir_dataflow::fmt::DebugWithContext<C> for Causes {}

impl JoinSemiLattice for Causes {
    fn join(&mut self, other: &Self) -> bool {
        if !other.reached {
            return false;
        }
        let size = (self.reached, self.moved.len(), self.unassigned.len());
        self.reached = true;
        self.moved.extend(&other.moved);
        self.unassigned.extend(&other.unassigned);
        size != (true, self.moved.len(), self.unassigned.len())
    }
}

impl Causes {
    fn assigned(&mut self, path: MovePathIndex) {
        self.moved.remove(&path);
        self.unassigned.remove(&path);
    }
}

struct Reasons<'a, 'tcx> {
    body: &'a Body<'tcx>,
    md: &'a MoveData<'tcx>,
}
impl Reasons<'_, '_> {
    fn effect(&self, state: &mut Causes, at: Location) {
        if !state.reached {
            return;
        }
        let block = &self.body[at.block];
        if let Some(s) = block.statements.get(at.statement_index) {
            if let StatementKind::StorageDead(l) | StatementKind::StorageLive(l) = s.kind {
                state
                    .moved
                    .retain(|&path| self.md.move_paths[path].place.local != l);
                state
                    .unassigned
                    .retain(|&path| self.md.move_paths[path].place.local != l);
                if matches!(s.kind, StatementKind::StorageLive(_)) {
                    on_lookup_result_bits(
                        self.md,
                        self.md.rev_lookup.find(Place::from(l).as_ref()),
                        |path| {
                            state.unassigned.insert(path);
                        },
                    );
                }
                return;
            }
        }
        // The primary effect includes MoveOuts and shallow/deep
        // assignments, but no result on the call's unwind edge.
        let drop_site = at.statement_index == block.statements.len()
            && matches!(block.terminator().kind, TerminatorKind::Drop { .. });
        drop_flag_effects_for_location(self.body, self.md, at, |path, effect| match effect {
            DropFlagState::Absent if !drop_site => {
                state.moved.insert(path);
            }
            DropFlagState::Present => state.assigned(path),
            _ => (),
        });
    }
}

impl<'tcx> Analysis<'tcx> for Reasons<'_, 'tcx> {
    type Domain = Causes;
    const NAME: &'static str = "rustviz_empty_place_causes";
    fn bottom_value(&self, _: &Body<'tcx>) -> Causes {
        Causes::default()
    }
    fn initialize_start_block(&self, body: &Body<'tcx>, state: &mut Causes) {
        state.reached = true;
        state.unassigned.extend(
            self.md
                .move_paths
                .iter_enumerated()
                .filter(|(_, p)| p.place.local.index() > body.arg_count)
                .map(|(i, _)| i),
        );
    }
    fn apply_primary_statement_effect(
        &self,
        state: &mut Causes,
        _: &Statement<'tcx>,
        at: Location,
    ) {
        self.effect(state, at);
    }
    fn apply_primary_terminator_effect<'m>(
        &self,
        state: &mut Causes,
        term: &'m Terminator<'tcx>,
        at: Location,
    ) -> TerminatorEdges<'m, 'tcx> {
        self.effect(state, at);
        term.edges()
    }
    fn apply_call_return_effect(
        &self,
        state: &mut Causes,
        _: BasicBlock,
        dst: CallReturnPlaces<'_, 'tcx>,
    ) {
        if state.reached {
            dst.for_each(|p| {
                on_lookup_result_bits(self.md, self.md.rev_lookup.find(p.as_ref()), |i| {
                    state.assigned(i)
                })
            });
        }
    }
}

/// Real and borrow-checking graphs have distinct MoveData. Keep
/// entry states with the analysis that computed them, so local
/// transfers, including caller return edges, cannot use another graph.
pub(super) struct History<'a, 'tcx>(Results<'tcx, Reasons<'a, 'tcx>>);

impl<'a, 'tcx> History<'a, 'tcx> {
    pub(super) fn new(tcx: TyCtxt<'tcx>, body: &'a Body<'tcx>, md: &'a MoveData<'tcx>) -> Self {
        Self(Reasons { body, md }.iterate_to_fixpoint(tcx, body, None))
    }
    pub(super) fn reached(&self, bb: BasicBlock) -> bool {
        self.0.entry_states[bb].reached
    }
    /// Union all incoming causes once per row. Different columns
    /// project the same set of paths, including untracked siblings.
    pub(super) fn over(&self, exits: &[Location], after: bool, unwinding: bool) -> Causes {
        let mut states = exits.iter().map(|&at| self.at(at, after, unwinding));
        let mut all = states.next().unwrap_or_default();
        for next in states {
            all.join(&next);
        }
        all
    }
    pub(super) fn at(&self, at: Location, after: bool, unwinding: bool) -> Causes {
        let mut state = self.0.entry_states[at.block].clone();
        let a = &self.0.analysis;
        for i in 0..at.statement_index + usize::from(after) {
            a.effect(
                &mut state,
                Location {
                    statement_index: i,
                    ..at
                },
            );
        }
        initialization::Cut::new(a.body, at, after, unwinding).finish(a, &mut state);
        state
    }
}
