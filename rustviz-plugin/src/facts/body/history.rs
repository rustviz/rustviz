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

/// Some of a body's move paths, a bit each: they are joined wherever two
/// ways meet.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub(super) struct Paths(Vec<u64>);
impl Paths {
    fn insert(&mut self, path: MovePathIndex) {
        let word = path.index() / 64;
        if self.0.len() <= word { self.0.resize(word + 1, 0); }
        self.0[word] |= 1 << (path.index() % 64);
    }
    fn remove(&mut self, path: MovePathIndex) {
        if let Some(word) = self.0.get_mut(path.index() / 64) { *word &= !(1 << (path.index() % 64)); }
    }
    /// Whether any came to it.
    fn add(&mut self, other: &Self) -> bool {
        if self.0.len() < other.0.len() { self.0.resize(other.0.len(), 0); }
        let mut more = false;
        for (have, new) in self.0.iter_mut().zip(&other.0) { more |= *have | new != *have; *have |= new; }
        more
    }
    pub(super) fn contains(&self, path: &MovePathIndex) -> bool {
        self.0.get(path.index() / 64).is_some_and(|word| word >> (path.index() % 64) & 1 != 0)
    }
    pub(super) fn is_disjoint(&self, of: &BTreeSet<MovePathIndex>) -> bool { !of.iter().any(|p| self.contains(p)) }
}

impl IntoIterator for Paths {
    type Item = MovePathIndex;
    type IntoIter = std::vec::IntoIter<MovePathIndex>;
    fn into_iter(self) -> Self::IntoIter {
        (0..self.0.len() * 64).map(MovePathIndex::from_usize).filter(|p| self.contains(p)).collect::<Vec<_>>().into_iter()
    }
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub(super) struct Causes {
    reached: bool,
    pub(super) moved: Paths,
    pub(super) unassigned: Paths,
}

impl<C> rustc_mir_dataflow::fmt::DebugWithContext<C> for Causes {}

impl JoinSemiLattice for Causes {
    fn join(&mut self, other: &Self) -> bool {
        if !other.reached {
            return false;
        }
        let first = !std::mem::replace(&mut self.reached, true);
        let (moved, unassigned) = (self.moved.add(&other.moved), self.unassigned.add(&other.unassigned));
        first || moved || unassigned
    }
}

impl Causes {
    fn assigned(&mut self, path: MovePathIndex) {
        self.moved.remove(path);
        self.unassigned.remove(path);
    }
}

struct Reasons<'a, 'tcx> {
    body: &'a Body<'tcx>,
    md: &'a MoveData<'tcx>,
    /// The move paths of each variable.
    of: rustc_index::IndexVec<Local, Vec<MovePathIndex>>,
}
impl Reasons<'_, '_> {
    fn effect(&self, state: &mut Causes, at: Location) {
        if !state.reached {
            return;
        }
        let block = &self.body[at.block];
        if let Some(s) = block.statements.get(at.statement_index) {
            if let StatementKind::StorageDead(l) | StatementKind::StorageLive(l) = s.kind {
                for &path in &self.of[l] { state.assigned(path); }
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
        for (i, p) in self.md.move_paths.iter_enumerated() { if p.place.local.index() > body.arg_count { state.unassigned.insert(i); } }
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
        let mut of = rustc_index::IndexVec::from_elem(Vec::new(), &body.local_decls);
        for (i, p) in md.move_paths.iter_enumerated() { of[p.place.local].push(i); }
        Self(Reasons { body, md, of }.iterate_to_fixpoint(tcx, body, None))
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
