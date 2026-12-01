//! MIR edges and observations used by the row planner. A drawn arm uses
//! its selected successor even when that successor is also a join block.

use super::schema::{location, DropRoute, Fact, LoanInfo, Occurrence, Row, ScopeEnds, SegmentPoint, TransientPlace};
use super::rows::real_predecessors;
use super::SourceArm;
use rustc_data_structures::fx::FxIndexMap;
use rustc_hir::HirId;
use rustc_middle::mir::visit::{NonMutatingUseContext, PlaceContext, Visitor};
use rustc_middle::mir::{BasicBlock, Body, Local, Location, Operand, Place, Rvalue, StatementKind, TerminatorKind};
use std::collections::{BTreeMap, BTreeSet};

/// An opt-in inventory of facts without a drawing boundary. Compiler
/// coordinates are included so the reason can be checked against MIR.
#[derive(Default, serde::Serialize)]
pub(crate) struct Census {
    pub totals: BTreeMap<&'static str, BTreeMap<&'static str, usize>>,
    pub unmapped: Vec<Unmapped>,
}

#[derive(serde::Serialize)]
pub(crate) struct Unmapped {
    kind: &'static str,
    reason: &'static str,
    #[serde(serialize_with = "location")]
    at: Location,
    #[serde(skip_serializing_if = "Option::is_none", serialize_with = "super::schema::optional_location")]
    successor: Option<Location>,
}

impl Census {
    pub(super) fn record(&mut self, kind: &'static str, effect: Occurrence, mapping: Result<Boundary, &'static str>) {
        let key = match mapping {
            Ok(Boundary::ArmEntry(_)) => "arm_entry",
            Ok(Boundary::Row(_)) => "row",
            Ok(Boundary::ArmExit(_)) => "arm_exit",
            Ok(Boundary::Join(_)) => "join",
            Ok(Boundary::ExitRoute(_)) => "exit_route",
            Ok(Boundary::LoopExit(_)) => "loop_exit",
            Ok(Boundary::Cleanup(_)) => "cleanup",
            Err(reason) => {
                self.unmapped.push(Unmapped { kind, reason, at: effect.at, successor: effect.successor });
                reason
            }
        };
        *self.totals.entry(kind).or_default().entry(key).or_default() += 1;
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Boundary {
    ArmEntry(SourceArm),
    /// The selected successor transfers control out of this scope.
    ExitRoute(SourceArm),
    /// The selected successor leaves the loop through its condition.
    LoopExit(SourceArm),
    Row(usize),
    ArmExit(SourceArm),
    Join(HirId),
    Cleanup(Location),
}

impl Boundary {
    pub(crate) fn entered(self) -> Option<SourceArm> {
        match self {
            Self::ArmEntry(arm) | Self::ExitRoute(arm) | Self::LoopExit(arm) => Some(arm),
            _ => None,
        }
    }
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
    pub(super) cleanup_releases: BTreeMap<(Local, SegmentPoint), SegmentPoint>,
}

impl<C> Default for LegMap<C> {
    fn default() -> Self {
        Self {
            branches: Default::default(), samples: Vec::new(), terminals: Vec::new(),
            incoming: BTreeMap::new(), flow: LegFlow::default(),
            cleanup: BTreeMap::new(), cleanup_releases: BTreeMap::new(),
        }
    }
}

#[derive(Debug)]
pub(crate) struct Cleanup<C> {
    pub place: TransientPlace,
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
            for target in data.terminator().successors() {
                let to = target.start_location();
                if !body[target].is_cleanup && executes(from, to) {
                    self.predecessors.entry(target).or_default().insert(from);
                }
            }
        }
    }

    fn last_effect(&self, at: Location, after: bool, local: Local) -> Option<Location> {
        let entry = at.block.start_location();
        let end = Location { statement_index: at.statement_index + usize::from(after), ..at };
        self.effects.changes.range(entry..end).rev()
            .find_map(|(&at, slots)| slots.contains(&local).then_some(at))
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
    pub(crate) fn executes_edge(&self, from: Location, to: Location) -> bool {
        to.statement_index == 0 && self.flow.predecessors.get(&to.block)
            .is_some_and(|predecessors| predecessors.contains(&from))
    }

    /// A conditional needs a visible fork only if at least two of its
    /// arms have executable inputs. A checked arm can have entries too.
    pub(crate) fn has_executable_fork(&self, branch: HirId) -> bool {
        self.branches.get(&branch).is_some_and(|branch| {
            branch.arms.values().filter(|arm| arm.entries.iter().any(|entry| {
                matches!(*entry, SegmentPoint::Edge { from, to } if self.executes_edge(from, to))
            })).nth(1).is_some()
        })
    }

    /// A candidate can commit on its real edge. If it was already
    /// selected by a switch, the candidate edge inherits that choice.
    pub(crate) fn release_boundary(
        &self, tcx: rustc_middle::ty::TyCtxt<'_>, body: &Body<'_>, facts: &super::BodyFacts,
        occurrence: Occurrence,
    ) -> Option<Boundary> {
        let from = occurrence.at;
        let to = occurrence.successor?;
        if !self.executes_edge(from, to) { return None; }
        if let Some(arm) = facts.entered(from, Some(to)) {
            return Some(super::control::entry_boundary(tcx, arm));
        }
        if !matches!(body[from.block].terminator().kind, TerminatorKind::FalseEdge { real_target, .. }
            if real_target == to.block)
        {
            return None;
        }
        super::control::candidate(tcx, body, from).or_else(|| {
            let entry = from.block.start_location();
            let mut incoming = self.flow.predecessors.get(&from.block)?.iter()
                .map(|&pred| facts.entered(pred, Some(entry)));
            let arm = incoming.next()??;
            incoming.all(|other| other == Some(arm)).then_some(arm)
        }).map(|arm| super::control::entry_boundary(tcx, arm))
    }

    /// A binding installed before every executable decision is already
    /// present when either leg opens. A later binding in a refutable
    /// chain must stay on the path that actually initialized it.
    pub(crate) fn holder_before_fork(&self, body: &Body<'_>, facts: &super::BodyFacts,
        branch: HirId, local: Local,
    ) -> bool {
        let Some(stores) = facts.binding_loans.get(&local) else { return false };
        let mut writes = stores.keys();
        let Some(&store) = writes.next().filter(|_| writes.next().is_none()) else { return false };
        let tests = facts.switches.iter().filter(|s| s.branch == Some(branch)
            && self.executes_edge(s.edge.switch, s.edge.successor.start_location()));
        let dom = body.basic_blocks.dominators();
        tests.clone().next().is_some() && tests.into_iter().all(|s| store != s.edge.switch && store.dominates(s.edge.switch, dom))
    }

    /// The only normal executable target of a folded switch.
    pub(crate) fn only_target(&self, from: Location) -> Option<Location> {
        let mut targets = self.flow.predecessors.iter()
            .filter_map(|(&block, predecessors)| predecessors.contains(&from).then_some(block.start_location()));
        targets.next().filter(|_| targets.next().is_none())
    }

    pub(crate) fn followed_by_reference_cleanup(&self, local: Local, release: SegmentPoint) -> bool {
        self.cleanup_releases.iter().any(|(&(slot, _), &edge)| slot == local && edge == release)
    }

    /// Link a cleanup input to the last release when a single normal
    /// route connects the two with no intervening change to the slot.
    pub(super) fn record_cleanup_releases(
        &mut self, body: &Body<'_>, rows: &[Row], scopes: &ScopeEnds,
        executes: impl Fn(Location, Location) -> bool,
    ) {
        // The cleanup links and leg flow use the same executable CFG.
        self.flow.record(body, &executes);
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

    pub(super) fn census(
        &self, body: &Body<'_>, rows: &[Row], loans: &[LoanInfo],
        has_column: impl Fn(Local) -> bool, has_synthetic_lender: impl Fn(usize) -> bool,
        executes: impl Fn(BasicBlock) -> bool,
    ) -> Census {
        let mut census = Census::default();
        let mut boundaries = BTreeMap::new();
        for sample in &self.samples {
            boundaries.insert(sample.output, sample.boundary);
        }
        for event in rows.iter().flat_map(|row| &row.facts) {
            let (kind, visible, point) = match &event.fact {
                Fact::Move { .. } => ("Move", event.place_local.is_some_and(&has_column), SegmentPoint::After(event.occurrence.at)),
                Fact::BorrowEnd { loan, .. } | Fact::HoldEnd { loan, .. } => {
                    let borrow_end = matches!(event.fact, Fact::BorrowEnd { .. });
                    let has_holder = event.end_places.iter().chain(&event.wording_end_places)
                        .any(|place| has_column(Local::from_usize(place.local)));
                    let has_lender = borrow_end && (has_synthetic_lender(*loan) || loans.iter().any(|info|
                        info.loan == *loan && !info.columns.is_empty()));
                    let at = event.occurrence.at;
                    let point = event.occurrence.successor.map_or(SegmentPoint::After(at), |to| SegmentPoint::Edge { from: at, to });
                    (if borrow_end { "BorrowEnd" } else { "HoldEnd" }, has_holder || has_lender, point)
                }
                _ => continue,
            };
            let mapping = if event.drop_route == DropRoute::Unwind { Err("unwind route") }
                else if !visible { Err("no displayed compiler place") }
                else if !executes(event.occurrence.at.block) { Err("checked-only or unreachable instruction") }
                else { boundaries.get(&point).copied().ok_or("no executable boundary at occurrence") };
            census.record(kind, event.occurrence, mapping);
        }
        for (block, data) in body.basic_blocks.iter_enumerated() {
            for (statement_index, stmt) in data.statements.iter().enumerate() {
                let StatementKind::StorageDead(local) = stmt.kind else { continue };
                let at = Location { block, statement_index };
                let effect = Occurrence { at, exit: None, successor: Some(at.successor_within_block()) };
                let mapping = if data.is_cleanup { Err("unwind route") }
                    else if !has_column(local) { Err("no displayed compiler place") }
                    else if !executes(block) { Err("checked-only or unreachable instruction") }
                    else if self.cleanup.contains_key(&at) || boundaries.contains_key(&SegmentPoint::Before(at)) {
                        Ok(Boundary::Cleanup(at))
                    } else { Err("no executable boundary at occurrence") };
                census.record("StorageDead", effect, mapping);
            }
        }
        census
    }

    pub(super) fn map_cells<T>(&self, convert: impl Fn(&C) -> T) -> LegMap<T> {
        let mut flow = self.flow.clone();
        flow.finish(self.incoming.keys().copied());
        LegMap {
            branches: self.branches.clone(), samples: self.samples.clone(), terminals: self.terminals.clone(),
            incoming: self.incoming.clone(), flow, cleanup_releases: self.cleanup_releases.clone(),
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

    /// Trace the reaching observations of this place through all normal
    /// predecessors. A place effect takes its compiler output as a new
    /// observation. A later merge keeps each reaching observation until
    /// the caller can prove agreement for the requested place.
    pub(super) fn incoming_points(
        &self, point: SegmentPoint, leg: &[SourceArm], local: Local,
    ) -> Option<BTreeSet<SegmentPoint>> {
        let at = match point {
            SegmentPoint::Before(at) | SegmentPoint::After(at) | SegmentPoint::Edge { from: at, .. } => at,
        };
        if leg.is_empty() || !self.flow.reached_from_shared.contains(&at.block) { return None; }
        let conflicts = |history: &Incoming| leg.iter().any(|selected|
            history.leg.iter().any(|arm| arm.branch == selected.branch && arm != selected));
        let selected = |history: &Incoming| leg.iter().all(|arm| history.leg.contains(arm));
        let mut work = vec![point];
        let mut visited = BTreeSet::new();
        let mut points = BTreeSet::new();
        let mut found_leg = false;
        while let Some(point) = work.pop() {
            if !visited.insert(point) { continue; }
            let (at, after) = match point {
                SegmentPoint::Before(at) => (at, false),
                SegmentPoint::After(at) | SegmentPoint::Edge { from: at, .. } => (at, true),
            };
            if let Some(effect) = self.flow.last_effect(at, after, local) {
                points.insert(if effect == at { point } else { SegmentPoint::After(effect) });
                continue;
            }
            let to = at.block.start_location();
            let incoming = self.incoming.get(&at.block)
                .filter(|target| target.histories.iter().any(selected) && target.histories.iter().any(conflicts));
            for &from in self.flow.predecessors.get(&at.block)? {
                let edge = SegmentPoint::Edge { from, to };
                let histories = incoming.into_iter().flat_map(|target| &target.histories)
                    .filter(|history| history.edge == edge);
                if histories.clone().any(selected) {
                    points.insert(edge);
                    found_leg = true;
                } else if histories.clone().next().is_none() || !histories.into_iter().all(conflicts) {
                    work.push(edge);
                }
            }
        }
        found_leg.then_some(points)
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
