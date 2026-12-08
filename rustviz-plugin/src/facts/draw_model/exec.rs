//! geo6 (a): the order a body's code runs in for drawing, and the one
//! drawn-row map read from it.
//!
//! The drawing DAG is MIR's forward CFG (no cleanup, no unwind edge, a
//! `FalseEdge`'s or `FalseUnwind`'s real target only; an imaginary edge
//! orders a block only no real edge reaches) without its back edges, plus
//! D13's "a loop's exits run after its last pass": an edge from every
//! block of a loop to every block its paths go on past it in. It is
//! acyclic for the reducible CFGs Rust source lowers to; `ExecOrder::build`
//! checks this and otherwise falls back to reverse postorder
//! (`ExecOrder::acyclic`, counted by `RV3_ROUTE_DUMP`).

use crate::facts::draw_model::Leg;
use super::super::schema::SegmentPoint;
use rustc_middle::mir::{BasicBlock, Body, Location, TerminatorKind};
use std::collections::{BTreeMap, BTreeSet};

/// A loop of the body: its head (the block its back edges go to), the
/// blocks of its code (its `break`s' paths included), and where its paths
/// go on past it (`exit_at`, in the blocks `exits`).
#[derive(Clone, Debug)]
pub(crate) struct NaturalLoop {
    pub head: BasicBlock,
    pub blocks: BTreeSet<BasicBlock>,
    pub exits: BTreeSet<BasicBlock>,
    pub exit_at: BTreeSet<Location>,
}

/// geo6 (a): the order a body's code runs in for drawing (D13: one pass;
/// a loop's exits after its last pass).
pub(crate) struct ExecOrder {
    /// Topological index of each block in the drawing DAG (Kahn's order,
    /// ties by reverse postorder).
    topo: BTreeMap<BasicBlock, u32>,
    /// The DAG's predecessors of each block (for row floors): its real
    /// forward ones, and a loop's blocks for the code after it.
    preds: BTreeMap<BasicBlock, Vec<BasicBlock>>,
    pub loops: Vec<NaturalLoop>,
    /// Whether the DAG was acyclic (else `topo` is reverse postorder).
    pub acyclic: bool,
}

/// A block's forward successors on the paths that run or are checked: a
/// `FalseEdge`'s or `FalseUnwind`'s real target, no cleanup block.
pub(crate) fn real_successors(body: &Body<'_>, block: BasicBlock) -> Vec<BasicBlock> {
    let term = body.basic_blocks[block].terminator();
    let targets: Vec<BasicBlock> = match term.kind {
        TerminatorKind::FalseEdge { real_target, .. } | TerminatorKind::FalseUnwind { real_target, .. } => vec![real_target],
        _ => term.successors().collect(),
    };
    targets.into_iter().filter(|s| !body.basic_blocks[*s].is_cleanup).collect()
}

/// A location's successors on the paths that run or are checked
/// (`real_successors` past a terminator).
pub(crate) fn location_successors(body: &Body<'_>, at: Location) -> Vec<Location> {
    if at.statement_index < body.basic_blocks[at.block].statements.len() {
        return vec![at.successor_within_block()];
    }
    real_successors(body, at.block).into_iter().map(|b| b.start_location()).collect()
}

impl ExecOrder {
    pub(crate) fn build(body: &Body<'_>, loops: &[super::LoopSpan]) -> Self {
        let doms = body.basic_blocks.dominators();
        let rpo: BTreeMap<BasicBlock, usize> = body.basic_blocks.reverse_postorder().iter().enumerate().map(|(i, b)| (*b, i)).collect();
        // (The blocks the start reaches, imaginary edges included: code
        // only the borrow checker reaches is ordered too.)
        let imaginary = |b: BasicBlock| match body.basic_blocks[b].terminator().kind {
            TerminatorKind::FalseEdge { imaginary_target: t, .. } if !body.basic_blocks[t].is_cleanup => Some(t),
            _ => None,
        };
        let mut nodes: BTreeSet<BasicBlock> = BTreeSet::new();
        let mut work = vec![rustc_middle::mir::START_BLOCK];
        while let Some(b) = work.pop() {
            if body.basic_blocks[b].is_cleanup || !nodes.insert(b) { continue; }
            work.extend(real_successors(body, b));
            work.extend(imaginary(b));
        }
        let back = |from: BasicBlock, to: BasicBlock| doms.dominates(to, from);
        let mut succ: BTreeMap<BasicBlock, BTreeSet<BasicBlock>> = BTreeMap::new();
        let mut preds: BTreeMap<BasicBlock, Vec<BasicBlock>> = BTreeMap::new();
        for &b in &nodes {
            for s in real_successors(body, b) {
                if !nodes.contains(&s) || back(b, s) { continue; }
                succ.entry(b).or_default().insert(s);
                preds.entry(s).or_default().push(b);
            }
            // (An imaginary edge orders its target only where no real edge
            // reaches it: an arm the borrow checker alone enters.)
            if let Some(t) = imaginary(b).filter(|t| !back(b, *t)) { succ.entry(b).or_default().insert(t); }
        }
        // The loops as written (`Routes::loops` with a head): from the head,
        // the code in the loop's span (or with no span of its own, a jump),
        // its `break`s' paths included, up to the first location past it
        // (rows.rs's `exit_scope` rule for a loop's exits).
        let mut drawn: Vec<NaturalLoop> = Vec::new();
        for lp in loops {
            let Some(head) = lp.head_at.map(|h| h.block).filter(|h| nodes.contains(h)) else { continue };
            let inside = |at: Location| { let span = body.source_info(at).span; span.is_dummy() || lp.span.contains(span.source_callsite()) };
            let mut blocks = BTreeSet::new();
            let mut exit_at = BTreeSet::new();
            let mut seen = BTreeSet::new();
            let mut work = vec![head.start_location()];
            while let Some(at) = work.pop() {
                if !seen.insert(at) { continue; }
                if !inside(at) { exit_at.insert(at); continue; }
                if at.statement_index == 0 { blocks.insert(at.block); }
                work.extend(location_successors(body, at).into_iter().filter(|s| s.block == at.block || !back(at.block, s.block)));
            }
            let exits: BTreeSet<BasicBlock> = exit_at.iter().map(|l| l.block).collect();
            // (A block the loop's last code shares with the code after it
            // is the code after it's.)
            blocks.retain(|b| !exits.contains(b));
            drawn.push(NaturalLoop { head, blocks, exits, exit_at });
        }
        let loops = drawn;
        // D13: a loop's exits run after its last pass.
        for lp in &loops {
            for b in &lp.blocks {
                for e in &lp.exits {
                    if b == e || back(*b, *e) { continue; }
                    if succ.entry(*b).or_default().insert(*e) { preds.entry(*e).or_default().push(*b); }
                }
            }
        }
        // Kahn's order, ties by reverse postorder.
        let mut indegree: BTreeMap<BasicBlock, usize> = nodes.iter().map(|b| (*b, 0)).collect();
        for ss in succ.values() { for s in ss { *indegree.get_mut(s).expect("node") += 1; } }
        let key = |b: BasicBlock| (rpo.get(&b).copied().unwrap_or(usize::MAX), b);
        let mut ready: BTreeSet<(usize, BasicBlock)> = indegree.iter().filter(|(_, d)| **d == 0).map(|(b, _)| key(*b)).collect();
        let mut topo: BTreeMap<BasicBlock, u32> = BTreeMap::new();
        while let Some(first) = ready.iter().next().copied() {
            ready.remove(&first);
            topo.insert(first.1, topo.len() as u32);
            for s in succ.get(&first.1).into_iter().flatten() {
                let d = indegree.get_mut(s).expect("node");
                *d -= 1;
                if *d == 0 { ready.insert(key(*s)); }
            }
        }
        let acyclic = topo.len() == nodes.len();
        if !acyclic {
            topo = nodes.iter().map(|b| (*b, rpo.get(b).copied().unwrap_or(usize::MAX) as u32)).collect();
        }
        ExecOrder { topo, preds, loops, acyclic }
    }

    pub(crate) fn topo(&self, block: BasicBlock) -> Option<u32> {
        self.topo.get(&block).copied()
    }

    /// A point's place in the order: its block's, then its statement, then
    /// before < after < an edge out of it.
    pub(crate) fn key(&self, point: SegmentPoint) -> (u32, usize, u8) {
        let (at, phase) = match point {
            SegmentPoint::Before(at) => (at, 0),
            SegmentPoint::After(at) => (at, 1),
            SegmentPoint::Edge { from, .. } => (from, 2),
        };
        (self.topo(at.block).unwrap_or(u32::MAX), at.statement_index, phase)
    }

    /// The DAG's predecessors of a block (no back edge, no imaginary one).
    pub(crate) fn preds(&self, block: BasicBlock) -> &[BasicBlock] {
        self.preds.get(&block).map_or(&[][..], Vec::as_slice)
    }

    /// The blocks in the order.
    pub(crate) fn blocks(&self) -> Vec<BasicBlock> {
        let mut out: Vec<BasicBlock> = self.topo.keys().copied().collect();
        out.sort_by_key(|b| self.topo[b]);
        out
    }
}

/// One observation the row plan places: a sample on one of its routes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct ObservationKey {
    pub sample: usize,
    /// The exit whose tail the observation is on (`ExitId`'s index), or
    /// `None` for the path that runs the sample otherwise.
    pub exit: Option<u16>,
}

/// One observation to place: where it is, the row its code is written on
/// (`preferred`), its route (a label), and how the row rule treats it.
pub(crate) struct RowInput {
    pub key: ObservationKey,
    pub point: SegmentPoint,
    pub preferred: usize,
    pub route: Leg,
    /// An exit tail's row (D47), whatever the floor.
    pub pinned: Option<usize>,
    pub capture: bool,
    pub exempt: bool,
}

/// geo6 (a): the one row authority. Every mark, arrow end, note home and
/// release end of an observation reads its row here.
#[derive(Default, Debug)]
pub(crate) struct DrawnRows {
    rows: BTreeMap<ObservationKey, usize>,
    /// The observations, per route, in execution order whose drawn rows
    /// went up and then down (A1's census, `RV3_ROW_ORDER`).
    pub inversions: Vec<(Leg, ObservationKey, usize, ObservationKey, usize)>,
}

impl DrawnRows {
    /// The row rule: visit observations in execution order; each is drawn
    /// no higher than what ran before it on its route and in the blocks
    /// before it, except an exit tail's (pinned to its exit's row) and a
    /// capture (on the closure's row). A location that shows nothing of
    /// its own (`floor_exempt`) raises no floor. `pin` gives an exit's row
    /// once its departure is placed (`ExitPoint::row`): it is asked in
    /// execution order.
    pub(crate) fn place(order: &ExecOrder, mut inputs: Vec<RowInput>, mut pin: impl FnMut(&RowInput, &BTreeMap<ObservationKey, usize>) -> Option<usize>) -> Self {
        inputs.sort_by_key(|i| (order.key(i.point), i.key));
        let mut floor_out: BTreeMap<BasicBlock, usize> = BTreeMap::new();
        // (An edge's observation, an arm's entry, raises the floor of the
        // path it starts only, not its source block's other ways out.)
        let mut edge_floor: BTreeMap<(BasicBlock, BasicBlock), usize> = BTreeMap::new();
        let mut last_row: BTreeMap<Leg, (ObservationKey, usize)> = BTreeMap::new();
        let mut rows: BTreeMap<ObservationKey, usize> = BTreeMap::new();
        let mut inversions = Vec::new();
        let mut by_block: BTreeMap<BasicBlock, Vec<RowInput>> = BTreeMap::new();
        for i in inputs {
            let at = match i.point { SegmentPoint::Before(l) | SegmentPoint::After(l) => l, SegmentPoint::Edge { from, .. } => from };
            by_block.entry(at.block).or_default().push(i);
        }
        let mut seen_route_rows: BTreeMap<Leg, (ObservationKey, usize)> = BTreeMap::new();
        for block in order.blocks() {
            let mut floor = order.preds(block).iter()
                .map(|p| floor_out.get(p).copied().unwrap_or(0).max(edge_floor.get(&(*p, block)).copied().unwrap_or(0))).max().unwrap_or(0);
            for i in by_block.remove(&block).unwrap_or_default() {
                let route_floor = last_row.get(&i.route).map_or(0, |(_, r)| *r);
                let row = match pin(&i, &rows).or(i.pinned) {
                    Some(row) => row,
                    None if i.capture => i.preferred,
                    None => i.preferred.max(floor).max(route_floor),
                };
                rows.insert(i.key, row);
                // (A location that shows nothing of its own may sit below
                // the code after it: it orders nothing.)
                if !i.exempt {
                    if let Some(&(k, r)) = seen_route_rows.get(&i.route) {
                        if row < r { inversions.push((i.route.clone(), k, r, i.key, row)); }
                    }
                    seen_route_rows.insert(i.route.clone(), (i.key, row));
                    match i.point {
                        SegmentPoint::Edge { from, to } if to.block != from.block => {
                            let e = edge_floor.entry((from.block, to.block)).or_insert(row);
                            *e = (*e).max(row);
                        }
                        _ => floor = floor.max(row),
                    }
                    let e = last_row.entry(i.route.clone()).or_insert((i.key, row));
                    if row >= e.1 { *e = (i.key, row); }
                }
            }
            floor_out.insert(block, floor);
        }
        DrawnRows { rows, inversions }
    }

    pub(crate) fn get(&self, key: ObservationKey) -> Option<usize> {
        self.rows.get(&key).copied()
    }
}
