//! MIR edges and observations used by the row planner. A drawn arm uses
//! its selected successor even when that successor is also a join block.

use super::schema::{Occurrence, SegmentPoint, PlaceId};
#[cfg(test)]
use super::schema::{Fact, Row};
#[cfg(test)]
use super::schema::ScopeEnds;
#[cfg(test)]
use super::rows::real_predecessors;
use super::SourceArm;
use rustc_data_structures::fx::FxIndexMap;
use rustc_hir::HirId;
use rustc_middle::mir::visit::{NonMutatingUseContext, PlaceContext, Visitor};
#[cfg(test)]
use rustc_middle::mir::TerminatorKind;
use rustc_middle::mir::{BasicBlock, Body, Local, Location, Operand, Place, Rvalue, StatementKind};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Boundary {
    ArmEntry(SourceArm),
    Row(usize),
    ArmExit(SourceArm),
    Join(HirId),
    Cleanup(Location),
}

#[derive(Clone, Debug)]
pub(crate) struct Sample {
    pub row: usize,
    pub leg: Vec<SourceArm>,
    pub boundary: Boundary,
    pub input: SegmentPoint,
    pub output: SegmentPoint,
    /// An observation can establish a seam without being an intra-row effect.
    pub effect: bool,
}

#[derive(Clone, Debug, Default)]
pub(crate) struct Arm {
    pub entries: Vec<SegmentPoint>,
    pub exits: Vec<SegmentPoint>,
}

#[derive(Clone, Debug, Default)]
pub(crate) struct Branch {
    pub arms: BTreeMap<usize, Arm>,
    pub join: Option<Location>,
    pub loop_head: Option<Location>,
}

#[derive(Debug)]
pub(crate) struct LegMap<C> {
    branches: FxIndexMap<HirId, Branch>,
    pub samples: Vec<Sample>,
    pub terminals: Vec<(usize, Vec<SourceArm>, SegmentPoint)>,
    pub(super) incoming: BTreeMap<BasicBlock, SharedTarget>,
    flow: LegFlow,
    pub cleanup: BTreeMap<Location, Vec<Cleanup<C>>>,
    #[cfg(test)]
    pub(super) cleanup_releases: BTreeMap<(Local, SegmentPoint), SegmentPoint>,
}

impl<C> Default for LegMap<C> {
    fn default() -> Self {
        Self {
            branches: Default::default(), samples: Vec::new(), terminals: Vec::new(),
            incoming: BTreeMap::new(), flow: LegFlow::default(),
            cleanup: BTreeMap::new(),
            #[cfg(test)]
            cleanup_releases: BTreeMap::new(),
        }
    }
}

#[derive(Debug)]
pub(crate) struct Cleanup<C> {
    pub place: PlaceId,
    pub effect: Occurrence,
    pub incoming: SegmentPoint,
    pub leg: Vec<SourceArm>,
    pub history: Vec<SourceArm>,
    pub row: usize,
    pub runs: bool,
    pub cells: C,
}

#[derive(Clone, Debug)]
pub(super) struct SharedTarget {
    pub histories: Vec<Incoming>,
}

/// A block can be reached from several drawn legs. Preserve each incoming
/// edge observation even though borrowck also has a merged block state.
#[derive(Clone, Debug)]
pub(super) struct Incoming {
    pub edge: SegmentPoint,
    pub leg: Vec<SourceArm>,
}

/// The shared-cleanup search crosses only bookkeeping and unrelated
/// constant stores. It has its own limits on which effects can share
/// the cleanup anchor.
pub(super) fn preserves_place(kind: &StatementKind<'_>, local: Local) -> bool {
    match kind {
        StatementKind::Nop | StatementKind::FakeRead(_) => true,
        StatementKind::StorageDead(slot) | StatementKind::StorageLive(slot) => *slot != local,
        StatementKind::Assign(assign) if matches!(&assign.1, Rvalue::Use(Operand::Constant(_))) =>
            assign.0.as_local().is_some_and(|slot| slot != local),
        _ => false,
    }
}

/// Initialization changes reported by MIR. Using the place contexts
/// covers both sides of an assignment and a call's normal return.
/// Borrow liveness comes from the fact snapshots at the boundaries.
#[derive(Clone, Debug, Default)]
struct SlotEffects {
    changes: BTreeMap<Location, BTreeSet<Local>>,
    accesses: BTreeMap<Location, BTreeSet<Local>>,
}

impl<'tcx> Visitor<'tcx> for SlotEffects {
    fn visit_place(&mut self, place: &Place<'tcx>, context: PlaceContext, at: Location) {
        if context.is_use() {
            self.accesses.entry(at).or_default().insert(place.local);
        }
        if matches!(context, PlaceContext::MutatingUse(_)
            | PlaceContext::NonMutatingUse(NonMutatingUseContext::Move))
        {
            self.changes.entry(at).or_default().insert(place.local);
        }
        self.super_place(place, context, at);
    }

    fn visit_statement(&mut self, stmt: &rustc_middle::mir::Statement<'tcx>, at: Location) {
        if let StatementKind::StorageLive(local) | StatementKind::StorageDead(local) = stmt.kind {
            self.changes.entry(at).or_default().insert(local);
            self.accesses.entry(at).or_default().insert(local);
        }
        self.super_statement(stmt, at);
    }
}

#[derive(Clone, Debug, Default)]
struct LegFlow {
    effects: SlotEffects,
    predecessors: BTreeMap<BasicBlock, BTreeSet<Location>>,
    reached_from_shared: BTreeSet<BasicBlock>,
}

impl LegFlow {
    fn record(&mut self, body: &Body<'_>, executes: &impl Fn(Location, Location) -> bool) {
        self.effects.visit_body(body);
        for (block, data) in body.basic_blocks.iter_enumerated() {
            if data.is_cleanup { continue; }
            let from = body.terminator_loc(block);
            for target in crate::facts::graph::borrow_edges(data.terminator()) {
                let to = target.start_location();
                if !body[target].is_cleanup && executes(from, to) {
                    self.predecessors.entry(target).or_default().insert(from);
                }
            }
        }
    }

    fn finish(&mut self, blocks: impl Iterator<Item = BasicBlock>) {
        let mut work: Vec<_> = blocks.collect();
        if work.is_empty() { return; }
        let mut successors = BTreeMap::<_, Vec<_>>::new();
        for (&target, predecessors) in &self.predecessors {
            for from in predecessors {
                successors.entry(from.block).or_default().push(target);
            }
        }
        while let Some(block) = work.pop() {
            if self.reached_from_shared.insert(block) {
                work.extend(successors.get(&block).into_iter().flatten().copied());
            }
        }
    }
}

pub(super) fn on_arm(mut leg: Vec<SourceArm>, selected: SourceArm) -> Vec<SourceArm> {
    leg.retain(|arm| arm.branch != selected.branch);
    leg.push(selected);
    leg
}

impl<C> LegMap<C> {
    /// Record executable CFG flow for leg analysis.
    pub(super) fn record_flow(
        &mut self, body: &Body<'_>, executes: impl Fn(Location, Location) -> bool,
    ) {
        self.flow.record(body, &executes);
    }

    /// Link a cleanup input to the last release when a single normal
    /// route connects the two with no intervening change to the slot.
    #[cfg(test)]
    pub(super) fn record_cleanup_releases(
        &mut self, body: &Body<'_>, rows: &[Row], scopes: &ScopeEnds,
        executes: impl Fn(Location, Location) -> bool,
    ) {
        let mut releases = BTreeSet::new();
        for event in rows.iter().flat_map(|row| &row.facts) {
            if !matches!(event.fact, Fact::BorrowEnd { .. } | Fact::HoldEnd { .. }) { continue; }
            let Occurrence { at: from, successor: Some(to), .. } = event.occurrence else { continue };
            for slot in event.end_places.iter().chain(&event.wording_end_places).filter(|slot| slot.projection.is_empty()) {
                releases.insert((Local::from_usize(slot.local), SegmentPoint::Edge { from, to }));
            }
        }
        for (local, input) in scopes.located_inputs() {
            if !body.local_decls[local].ty.is_ref() { continue; }
            let mut at = match input {
                SegmentPoint::Before(at) => at,
                SegmentPoint::Edge { to, .. } => to,
                SegmentPoint::After(_) => continue,
            };
            let mut visited = BTreeSet::new();
            while visited.insert(at) {
                let from = if let Some(index) = at.statement_index.checked_sub(1) {
                    Location { statement_index: index, ..at }
                } else {
                    let previous = real_predecessors(body, at.block);
                    let mut heads = previous.into_iter().map(|block| body.terminator_loc(block))
                        .filter(|&from| executes(from, at));
                    let Some(from) = heads.next().filter(|_| heads.next().is_none()) else { break };
                    from
                };
                if !executes(from, at) { break; }
                let edge = SegmentPoint::Edge { from, to: at };
                if releases.contains(&(local, edge)) {
                    self.cleanup_releases.insert((local, input), edge);
                    break;
                }
                if self.flow.effects.accesses.get(&from).is_some_and(|slots| slots.contains(&local)) {
                    break;
                }
                // A tuple result can be assembled and its staging
                // temporaries cleaned up between the call and this slot's
                // cleanup. The backward walk already proved a single
                // normal route and stops at any use of the slot.
                if from == body.terminator_loc(from.block)
                    && !matches!(body[from.block].terminator().kind, TerminatorKind::Goto { .. } | TerminatorKind::Drop { .. })
                {
                    break;
                }
                at = from;
            }
        }
    }

    pub(super) fn map_cells<T>(&self, convert: impl Fn(&C) -> T) -> LegMap<T> {
        let mut flow = self.flow.clone();
        flow.finish(self.incoming.keys().copied());
        LegMap {
            branches: self.branches.clone(), samples: self.samples.clone(), terminals: self.terminals.clone(),
            incoming: self.incoming.clone(), flow,
            #[cfg(test)]
            cleanup_releases: self.cleanup_releases.clone(),
            cleanup: self.cleanup.iter().map(|(&at, inputs)| {
                (at, inputs.iter().map(|input| Cleanup {
                    place: input.place.clone(), effect: input.effect, incoming: input.incoming,
                    leg: input.leg.clone(), history: input.history.clone(), row: input.row,
                    runs: input.runs, cells: convert(&input.cells),
                }).collect())
            }).collect(),
        }
    }

    pub(super) fn shared_target(&mut self, body: &Body<'_>, block: BasicBlock, histories: Vec<Incoming>) {
        if let Some(first) = histories.first().filter(|first| histories.iter().any(|next|
            !super::table::same_arm_path(&first.leg, &next.leg))) {
            debug_assert!(matches!(first.edge, SegmentPoint::Edge { from, to }
                if from == body.terminator_loc(from.block) && to == block.start_location()));
            self.incoming.insert(block, SharedTarget { histories });
        }
    }

    pub(super) fn branch(&mut self, branch: HirId) -> &mut Branch {
        self.branches.entry(branch).or_default()
    }

    pub(super) fn arm(&self, arm: SourceArm) -> Option<&Arm> {
        self.branches.get(&arm.branch)?.arms.get(&arm.index)
    }

    pub(super) fn join(&self, branch: HirId) -> Option<Location> {
        self.branches.get(&branch)?.join
    }

    pub(super) fn entries(&self) -> impl Iterator<Item = (SourceArm, SegmentPoint)> + '_ {
        self.branches.iter().flat_map(|(&branch, data)| {
            data.arms.iter().flat_map(move |(&index, arm)| {
                // The loop head also receives initial entries and backedges.
                // Only the condition's selected successors open drawn arms.
                arm.entries.iter().copied().filter(move |point| !matches!(point,
                    SegmentPoint::Edge { to, .. } if data.loop_head.is_some_and(|head| head.block == to.block)))
                    .map(move |point| (SourceArm { branch, index }, point))
            })
        })
    }

    pub(super) fn exits(&self) -> impl Iterator<Item = (SourceArm, SegmentPoint)> + '_ {
        self.branches.iter().filter(|(_, data)| data.loop_head.is_none()
            || data.arms.get(&1).is_some_and(|exit| !exit.entries.is_empty())).flat_map(|(&branch, data)| {
            data.arms.iter().flat_map(move |(&index, arm)| {
                arm.exits.iter().copied().map(move |point| (SourceArm { branch, index }, point))
            })
        })
    }
}
