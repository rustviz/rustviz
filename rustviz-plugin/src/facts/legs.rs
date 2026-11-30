//! MIR edges and observations used by the row planner. A drawn arm uses
//! its selected successor even when that successor is also a join block.

use super::schema::{location, DropRoute, Fact, LoanInfo, Occurrence, Row, ScopeEnds, SegmentPoint, TransientPlace};
use super::rows::real_predecessors;
use super::SourceArm;
use rustc_data_structures::fx::FxIndexMap;
use rustc_hir::HirId;
use rustc_middle::mir::{BasicBlock, Body, Local, Location, Operand, Rvalue, StatementKind, TerminatorKind};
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
    pub cleanup: BTreeMap<Location, Vec<Cleanup<C>>>,
    pub(super) cleanup_releases: BTreeMap<(Local, SegmentPoint), SegmentPoint>,
}

impl<C> Default for LegMap<C> {
    fn default() -> Self {
        Self {
            branches: Default::default(), samples: Vec::new(), terminals: Vec::new(),
            incoming: BTreeMap::new(), cleanup: BTreeMap::new(), cleanup_releases: BTreeMap::new(),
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
    pub prefix: Vec<Prefix>,
}

/// A block can be reached from several drawn legs. Preserve each incoming
/// edge observation even though borrowck also has a merged block state.
#[derive(Clone, Debug)]
pub(super) struct Incoming {
    pub edge: SegmentPoint,
    pub leg: Vec<SourceArm>,
}

/// The prefix can carry an incoming cell only through instructions that
/// cannot change its place. Loan states must be checked separately.
pub(super) fn preserves_place(kind: &StatementKind<'_>, local: Local) -> bool {
    Prefix::of(kind).preserves(local)
}

#[derive(Clone, Copy, Debug)]
pub(super) enum Prefix {
    Preserves,
    Touches(Local),
    Unknown,
}

impl Prefix {
    fn of(kind: &StatementKind<'_>) -> Self {
        match kind {
            StatementKind::Nop | StatementKind::FakeRead(_) => Self::Preserves,
            StatementKind::StorageDead(slot) | StatementKind::StorageLive(slot) => Self::Touches(*slot),
            StatementKind::Assign(assign) if matches!(&assign.1, Rvalue::Use(Operand::Constant(_))) =>
                assign.0.as_local().map_or(Self::Unknown, Self::Touches),
            _ => Self::Unknown,
        }
    }

    pub(super) fn preserves(self, local: Local) -> bool {
        match self {
            Self::Preserves => true,
            Self::Touches(slot) => slot != local,
            Self::Unknown => false,
        }
    }
}

pub(super) fn on_arm(mut leg: Vec<SourceArm>, selected: SourceArm) -> Vec<SourceArm> {
    leg.retain(|arm| arm.branch != selected.branch);
    leg.push(selected);
    leg
}

impl<C> LegMap<C> {
    /// Link a cleanup input to the last release when a single normal
    /// route connects the two with no intervening change to the slot.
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
                let data = &body[from.block];
                let transparent = data.statements.get(from.statement_index).map_or_else(
                    || matches!(data.terminator().kind, TerminatorKind::Goto { .. }),
                    |stmt| preserves_place(&stmt.kind, local),
                );
                if !transparent { break; }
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
        LegMap {
            branches: self.branches.clone(), samples: self.samples.clone(), terminals: self.terminals.clone(),
            incoming: self.incoming.clone(), cleanup_releases: self.cleanup_releases.clone(),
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
            debug_assert!(matches!(first.edge, SegmentPoint::Edge { to, .. } if to.block == block));
            let prefix = body[block].statements.iter().map(|stmt| Prefix::of(&stmt.kind)).collect();
            self.incoming.insert(block, SharedTarget { histories, prefix });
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
        self.branches.iter().filter(|(_, data)| data.loop_head.is_none()).flat_map(|(&branch, data)| {
            data.arms.iter().flat_map(move |(&index, arm)| {
                arm.entries.iter().copied().map(move |point| (SourceArm { branch, index }, point))
            })
        })
    }

    pub(super) fn exits(&self) -> impl Iterator<Item = (SourceArm, SegmentPoint)> + '_ {
        self.branches.iter().filter(|(_, data)| data.loop_head.is_none()).flat_map(|(&branch, data)| {
            data.arms.iter().flat_map(move |(&index, arm)| {
                arm.exits.iter().copied().map(move |point| (SourceArm { branch, index }, point))
            })
        })
    }
}
