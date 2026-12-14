//! geo6 (a) & S8 (CR50): the order a body's code runs in, its CFG
//! dominance/reachability queries, and the one drawn-row map read from it.
//!
//! The drawing DAG is MIR's forward CFG (no cleanup, no unwind edge, a
//! `FalseEdge`'s or `FalseUnwind`'s real target only; an imaginary edge
//! orders a block only no real edge reaches) without its back edges, plus
//! D13's "a loop's exits run after its last pass": an edge from every
//! block of a loop to every block its paths go on past it in. It is
//! acyclic for the reducible CFGs Rust source lowers to; `ExecOrder::build`
//! checks this and otherwise falls back to reverse postorder
//! (`ExecOrder::acyclic`, counted by `RV3_ROUTE_DUMP`).
//!
//! S8 adds CFG dominance, full reachability (with loop back-edges), acyclic
//! forward reachability (without back-edges), and checked-path reachability
//! (`FalseEdge` imaginary targets included), exposed through typed
//! [`ExecPos`] and [`ExecKey`] queries so "later", "earlier", "before",
//! "after" and "between" never compare source row numbers.

use crate::facts::draw_model::Leg;
use super::super::schema::SegmentPoint;
use rustc_middle::mir::{BasicBlock, Body, Location, TerminatorKind};
use std::collections::{BTreeMap, BTreeSet};

/// A point's position in the body's acyclic execution order (drawing DAG):
/// topological block index, statement index within the block, and phase
/// (`Before = 0 < After = 1 < Edge = 2`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct ExecKey {
    pub topo: u32,
    pub statement: usize,
    pub phase: u8,
}

impl ExecKey {
    /// Sentinel larger than every real execution key (for `min_by_key` fallbacks,
    /// so structural boundaries with no MIR location sort after real ones).
    pub(crate) const MAX: Self = Self { topo: u32::MAX, statement: usize::MAX, phase: u8::MAX };
}

/// A MIR execution position for [`ExecOrder`] queries: a location or segment
/// point. Callers pass `Location` or `SegmentPoint` via `Into<ExecPos>` —
/// never a source row number.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct ExecPos {
    pub at: Location,
    /// `0` = function entry (before `START_BLOCK[0]`), `1` = `Before`,
    /// `2` = `After` / statement location, `3` = `Edge`.
    pub phase: u8,
    /// When built from `SegmentPoint::Edge { to, .. }`, the target location
    /// that taking the edge already commits to.
    pub edge_to: Option<Location>,
}

impl ExecPos {
    /// Function entry: strictly before the first statement of `START_BLOCK`.
    pub(crate) fn entry() -> Self {
        Self { at: Location::START, phase: 0, edge_to: None }
    }
}

impl From<Location> for ExecPos {
    fn from(at: Location) -> Self {
        Self { at, phase: 2, edge_to: None }
    }
}

impl From<SegmentPoint> for ExecPos {
    fn from(point: SegmentPoint) -> Self {
        match point {
            SegmentPoint::Before(at) => Self { at, phase: 1, edge_to: None },
            SegmentPoint::After(at) => Self { at, phase: 2, edge_to: None },
            SegmentPoint::Edge { from, to } => Self { at: from, phase: 3, edge_to: Some(to) },
        }
    }
}

/// A loop of the body: its head (the block its back edges go to), the
/// blocks of its code (its `break`s' paths included), and where its paths
/// go on past it (`exit_at`, in the blocks `exits`).
#[derive(Clone, Debug)]
pub(crate) struct NaturalLoop {
    pub head: BasicBlock,
    pub blocks: BTreeSet<BasicBlock>,
    /// Every MIR location inside the loop's span reachable from `head`
    /// without leaving the loop (including statements in blocks that also
    /// contain an exit terminator such as `return`).
    pub body_locs: BTreeSet<Location>,
    pub exits: BTreeSet<BasicBlock>,
    pub exit_at: BTreeSet<Location>,
    /// Entry test whose other real arm can leave before the first pass.
    pub entry_bypass: Option<Location>,
}

/// geo6 (a) & S8 (CR50): the execution order and CFG relations of a body.
#[derive(Clone, Debug, Default)]
pub(crate) struct ExecOrder {
    block_count: usize,
    words: usize,
    /// Reverse-postorder position of each block (indexed by `bb.index()`),
    /// `usize::MAX` if unreachable.
    rpo: Vec<usize>,
    /// Topological index of each block in the drawing DAG (Kahn's order,
    /// ties by reverse postorder).
    topo: BTreeMap<BasicBlock, u32>,
    /// Flat lookup table mirroring `topo` (indexed by `bb.index()`).
    topo_vec: Vec<u32>,
    /// The DAG's predecessors of each block (for row floors): its real
    /// forward ones, and a loop's blocks for the code after it.
    preds: BTreeMap<BasicBlock, Vec<BasicBlock>>,
    /// Dominance bitset: `dom(a, b)` iff `a` dominates `b` in MIR's CFG.
    dom: Vec<u64>,
    /// Full real-edge non-cleanup reachability (>= 1 edge, including back-edges).
    reach: Vec<u64>,
    /// Forward acyclic real-edge reachability (>= 1 edge, excluding back-edges).
    dag_reach: Vec<u64>,
    pub loops: Vec<NaturalLoop>,
    /// Whether the DAG was acyclic (else `topo` is reverse postorder).
    pub acyclic: bool,
}

#[inline]
fn set_bit(bits: &mut [u64], words: usize, from: usize, to: usize) {
    bits[from * words + (to >> 6)] |= 1u64 << (to & 63);
}

#[inline]
fn has_bit(bits: &[u64], words: usize, block_count: usize, from: usize, to: usize) -> bool {
    if from >= block_count || to >= block_count || words == 0 { return false; }
    (bits[from * words + (to >> 6)] & (1u64 << (to & 63))) != 0
}

fn compute_reach(
    block_count: usize,
    words: usize,
    nodes: &BTreeSet<BasicBlock>,
    succs: impl Fn(BasicBlock) -> Vec<BasicBlock>,
) -> Vec<u64> {
    let mut bits = vec![0u64; block_count * words];
    let mut work = Vec::new();
    for &start in nodes {
        let s_ix = start.index();
        work.clear();
        for next in succs(start) {
            if nodes.contains(&next) { work.push(next); }
        }
        while let Some(b) = work.pop() {
            let b_ix = b.index();
            if has_bit(&bits, words, block_count, s_ix, b_ix) { continue; }
            set_bit(&mut bits, words, s_ix, b_ix);
            for next in succs(b) {
                if nodes.contains(&next) { work.push(next); }
            }
        }
    }
    bits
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

// Use the real MIR graph, never the drawing DAG (which gives every
// block an edge to the exit). Follow the entry code up to the first
// decision. Its exit arm may contain a falseEdge shim, but must reach
// the exit without another decision or a trip around the loop.
fn entry_bypass(body: &Body<'_>, head: BasicBlock, exits: &BTreeSet<BasicBlock>) -> Option<Location> {
    let mut seen = BTreeSet::new();
    let mut bb = head;
    while seen.insert(bb) && !exits.contains(&bb) {
        let successors = real_successors(body, bb);
        if let [next] = successors.as_slice() {
            bb = *next;
            continue;
        }
        if !matches!(body[bb].terminator().kind, TerminatorKind::SwitchInt { .. }) { return None; }
        for mut arm in successors {
            let mut path = BTreeSet::new();
            while path.insert(arm) && !seen.contains(&arm) {
                if exits.contains(&arm) { return Some(body.terminator_loc(bb)); }
                let data = &body[arm];
                if !data.statements.is_empty() { break; }
                match data.terminator().kind {
                    TerminatorKind::Goto { target } | TerminatorKind::FalseEdge { real_target: target, .. } => arm = target,
                    _ => break,
                }
            }
        }
        break;
    }
    None
}

impl ExecOrder {
    /// Build execution order from a MIR body when HIR `LoopSpan`s aren't
    /// available yet (for example in `facts::body`): natural loops are
    /// derived from MIR back-edges via dominators.
    pub(crate) fn build_from_body(body: &Body<'_>) -> Self {
        Self::build(body, &[])
    }

    pub(crate) fn build(body: &Body<'_>, loops: &[super::LoopSpan]) -> Self {
        let block_count = body.basic_blocks.len();
        let words = block_count.div_ceil(64);
        let doms = body.basic_blocks.dominators();
        let mut rpo_vec = vec![usize::MAX; block_count];
        for (i, b) in body.basic_blocks.reverse_postorder().iter().enumerate() {
            rpo_vec[b.index()] = i;
        }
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
        let back = |from: BasicBlock, to: BasicBlock| doms.is_reachable(from) && doms.is_reachable(to) && doms.dominates(to, from);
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
            let mut body_locs = BTreeSet::new();
            let mut exit_at = BTreeSet::new();
            let mut seen = BTreeSet::new();
            let mut work = vec![head.start_location()];
            while let Some(at) = work.pop() {
                if !seen.insert(at) { continue; }
                if !inside(at) { exit_at.insert(at); continue; }
                body_locs.insert(at);
                if at.statement_index == 0 { blocks.insert(at.block); }
                work.extend(location_successors(body, at).into_iter().filter(|s| s.block == at.block || !back(at.block, s.block)));
            }
            let exits: BTreeSet<BasicBlock> = exit_at.iter().map(|l| l.block).collect();
            // (A block the loop's last code shares with the code after it
            // is the code after it's.)
            blocks.retain(|b| !exits.contains(b));
            let entry_bypass = lp.test_exit.and_then(|_| entry_bypass(body, head, &exits));
            drawn.push(NaturalLoop { head, blocks, body_locs, exits, exit_at, entry_bypass });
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
        let key = |b: BasicBlock| (rpo_vec[b.index()], b);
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
            topo = nodes.iter().map(|b| (*b, rpo_vec[b.index()] as u32)).collect();
        }
        let mut topo_vec = vec![u32::MAX; block_count];
        for (&b, &t) in &topo { topo_vec[b.index()] = t; }
        // Dominance bitset from MIR dominators (walk immediate dominators).
        let mut dom = vec![0u64; block_count * words];
        for &b in &nodes {
            if !doms.is_reachable(b) { continue; }
            let mut cur = b;
            loop {
                set_bit(&mut dom, words, cur.index(), b.index());
                let Some(idom) = doms.immediate_dominator(cur) else { break };
                if idom == cur { break; }
                cur = idom;
            }
        }
        let reach = compute_reach(block_count, words, &nodes, |b| real_successors(body, b));
        let dag_reach = compute_reach(block_count, words, &nodes, |b| {
            real_successors(body, b).into_iter().filter(|&s| !back(b, s)).collect()
        });
        ExecOrder {
            block_count, words, rpo: rpo_vec, topo, topo_vec, preds,
            dom,
            reach, dag_reach, loops, acyclic,
        }
    }

    pub(crate) fn topo(&self, block: BasicBlock) -> Option<u32> {
        let t = self.topo_vec.get(block.index()).copied().unwrap_or(u32::MAX);
        (t != u32::MAX).then_some(t)
    }

    /// Reverse-postorder position of `block`, or `usize::MAX` if unreachable.
    pub(crate) fn rpo(&self, block: BasicBlock) -> usize {
        self.rpo.get(block.index()).copied().unwrap_or(usize::MAX)
    }

    /// Reverse-postorder position and statement index (for same-row ordering).
    pub(crate) fn rpo_key(&self, at: Location) -> (usize, usize) {
        (self.rpo(at.block), at.statement_index)
    }

    /// A point's place in the acyclic drawing-DAG execution order: its block's
    /// topological index, then its statement, then before < after < edge.
    pub(crate) fn key(&self, point: impl Into<ExecPos>) -> ExecKey {
        let pos = point.into();
        ExecKey {
            topo: self.topo(pos.at.block).unwrap_or(u32::MAX),
            statement: pos.at.statement_index,
            phase: pos.phase,
        }
    }

    /// Statement-level position in the acyclic drawing-DAG execution order
    /// (ignoring `Before`/`After`/`Edge` phase).
    pub(crate) fn location_key(&self, at: Location) -> (u32, usize) {
        (self.topo(at.block).unwrap_or(u32::MAX), at.statement_index)
    }

    /// Whether `a` precedes `b` in the acyclic drawing-DAG execution order
    /// (total tie-breaking order; use `can_reach` / `acyclic_reaches` to test
    /// CFG execution reachability across branches).
    pub(crate) fn before(&self, a: impl Into<ExecPos>, b: impl Into<ExecPos>) -> bool {
        self.key(a) < self.key(b)
    }

    /// Whether `dom` dominates `target` in MIR's CFG.
    pub(crate) fn block_dominates(&self, dom: BasicBlock, target: BasicBlock) -> bool {
        has_bit(&self.dom, self.words, self.block_count, dom.index(), target.index())
    }

    /// Whether every path from entry to `target` runs `dom` at or before `target`.
    pub(crate) fn dominates(&self, dom: impl Into<ExecPos>, target: impl Into<ExecPos>) -> bool {
        let (d, t) = (dom.into(), target.into());
        if !self.block_dominates(d.at.block, t.at.block) { return false; }
        d.at.block != t.at.block || (d.at.statement_index, d.phase) <= (t.at.statement_index, t.phase)
    }

    /// Whether `to` is reachable from `from` via >= 1 real non-cleanup CFG edge
    /// (including loop back-edges).
    pub(crate) fn block_reaches(&self, from: BasicBlock, to: BasicBlock) -> bool {
        has_bit(&self.reach, self.words, self.block_count, from.index(), to.index())
    }

    /// Whether `to` is reachable from `from` via >= 1 forward non-back-edge
    /// real CFG edge (same pass, no loop wrap-around).
    pub(crate) fn block_dag_reaches(&self, from: BasicBlock, to: BasicBlock) -> bool {
        has_bit(&self.dag_reach, self.words, self.block_count, from.index(), to.index())
    }

    /// Whether `to` can execute at or after `from` along some real CFG path
    /// (including a later iteration of a loop).
    pub(crate) fn can_reach(&self, from: impl Into<ExecPos>, to: impl Into<ExecPos>) -> bool {
        let (a, b) = (from.into(), to.into());
        if let Some(edge_to) = a.edge_to {
            return (edge_to.block == b.at.block && edge_to.statement_index <= b.at.statement_index)
                || self.block_reaches(edge_to.block, b.at.block);
        }
        (a.at.block == b.at.block && (a.at.statement_index, a.phase) <= (b.at.statement_index, b.phase))
            || self.block_reaches(a.at.block, b.at.block)
    }

    /// Whether `to` can execute strictly later than `from` along some real CFG
    /// path (including a later iteration of a loop).
    pub(crate) fn strictly_can_reach(&self, from: impl Into<ExecPos>, to: impl Into<ExecPos>) -> bool {
        let (a, b) = (from.into(), to.into());
        if let Some(edge_to) = a.edge_to {
            return (edge_to.block == b.at.block && edge_to.statement_index <= b.at.statement_index)
                || self.block_reaches(edge_to.block, b.at.block);
        }
        (a.at.block == b.at.block && (a.at.statement_index, a.phase) < (b.at.statement_index, b.phase))
            || self.block_reaches(a.at.block, b.at.block)
    }

    /// Whether `to` can execute at or after `from` along a forward non-back-edge
    /// real CFG path (same pass, no loop wrap-around).
    pub(crate) fn acyclic_reaches(&self, from: impl Into<ExecPos>, to: impl Into<ExecPos>) -> bool {
        let (a, b) = (from.into(), to.into());
        if let Some(edge_to) = a.edge_to {
            return (edge_to.block == b.at.block && edge_to.statement_index <= b.at.statement_index)
                || self.block_dag_reaches(edge_to.block, b.at.block);
        }
        (a.at.block == b.at.block && (a.at.statement_index, a.phase) <= (b.at.statement_index, b.phase))
            || self.block_dag_reaches(a.at.block, b.at.block)
    }

    /// Whether `to` can execute strictly later than `from` along a forward
    /// non-back-edge real CFG path (same pass, no loop wrap-around).
    pub(crate) fn strictly_acyclic_reaches(&self, from: impl Into<ExecPos>, to: impl Into<ExecPos>) -> bool {
        let (a, b) = (from.into(), to.into());
        if let Some(edge_to) = a.edge_to {
            return (edge_to.block == b.at.block && edge_to.statement_index <= b.at.statement_index)
                || self.block_dag_reaches(edge_to.block, b.at.block);
        }
        (a.at.block == b.at.block && (a.at.statement_index, a.phase) < (b.at.statement_index, b.phase))
            || self.block_dag_reaches(a.at.block, b.at.block)
    }

    /// Whether `mid` can execute on some real CFG path from `from` to `to`
    /// (inclusive of endpoints; includes loop back-edges).
    pub(crate) fn between(&self, from: impl Into<ExecPos>, mid: impl Into<ExecPos>, to: impl Into<ExecPos>) -> bool {
        let (a, m, b) = (from.into(), mid.into(), to.into());
        self.can_reach(a, m) && self.can_reach(m, b)
    }

    /// The natural loop with the given header block, if any.
    pub(crate) fn loop_of_head(&self, head: BasicBlock) -> Option<&NaturalLoop> {
        self.loops.iter().find(|lp| lp.head == head)
    }

    /// Whether `pos` lies inside the natural loop headed at `head`.
    pub(crate) fn in_loop(&self, head: BasicBlock, pos: impl Into<ExecPos>) -> bool {
        let p = pos.into().at;
        self.loop_of_head(head).is_some_and(|lp| lp.body_locs.contains(&p) || lp.blocks.contains(&p.block))
    }

    /// Whether `pos` executes before entering the loop headed at `head`
    /// (outside the loop and able to reach `head` without back-edges).
    pub(crate) fn before_loop(&self, head: BasicBlock, pos: impl Into<ExecPos>) -> bool {
        let p = pos.into();
        !self.in_loop(head, p) && self.strictly_acyclic_reaches(p, head.start_location())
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

#[cfg(test)]
mod tests {
    use super::*;

    /// Build an `ExecOrder` directly from a small directed graph for unit tests.
    fn from_graph(
        block_count: usize,
        edges: &[(usize, usize)],
        back_edges: &[(usize, usize)],
        dom_pairs: &[(usize, usize)],
        rpo_order: &[usize],
        loops: Vec<NaturalLoop>,
    ) -> ExecOrder {
        let words = block_count.div_ceil(64);
        let nodes: BTreeSet<BasicBlock> = (0..block_count).map(BasicBlock::from_usize).collect();
        let mut rpo = vec![usize::MAX; block_count];
        for (i, &b) in rpo_order.iter().enumerate() { rpo[b] = i; }
        let back_set: BTreeSet<(usize, usize)> = back_edges.iter().copied().collect();
        let mut all_succs: BTreeMap<BasicBlock, Vec<BasicBlock>> = BTreeMap::new();
        let mut dag_succs: BTreeMap<BasicBlock, BTreeSet<BasicBlock>> = BTreeMap::new();
        let mut preds: BTreeMap<BasicBlock, Vec<BasicBlock>> = BTreeMap::new();
        for &(a, b) in edges {
            let (ba, bb) = (BasicBlock::from_usize(a), BasicBlock::from_usize(b));
            all_succs.entry(ba).or_default().push(bb);
            if !back_set.contains(&(a, b)) {
                dag_succs.entry(ba).or_default().insert(bb);
                preds.entry(bb).or_default().push(ba);
            }
        }
        let mut indegree: BTreeMap<BasicBlock, usize> = nodes.iter().map(|b| (*b, 0)).collect();
        for ss in dag_succs.values() { for s in ss { *indegree.get_mut(s).unwrap() += 1; } }
        let key = |b: BasicBlock| (rpo[b.index()], b);
        let mut ready: BTreeSet<(usize, BasicBlock)> = indegree.iter().filter(|(_, d)| **d == 0).map(|(b, _)| key(*b)).collect();
        let mut topo: BTreeMap<BasicBlock, u32> = BTreeMap::new();
        while let Some(first) = ready.iter().next().copied() {
            ready.remove(&first);
            topo.insert(first.1, topo.len() as u32);
            for s in dag_succs.get(&first.1).into_iter().flatten() {
                let d = indegree.get_mut(s).unwrap();
                *d -= 1;
                if *d == 0 { ready.insert(key(*s)); }
            }
        }
        let acyclic = topo.len() == nodes.len();
        let mut topo_vec = vec![u32::MAX; block_count];
        for (&b, &t) in &topo { topo_vec[b.index()] = t; }
        let mut dom = vec![0u64; block_count * words];
        for &(a, b) in dom_pairs { set_bit(&mut dom, words, a, b); }
        let reach = compute_reach(block_count, words, &nodes, |b| all_succs.get(&b).cloned().unwrap_or_default());
        let dag_reach = compute_reach(block_count, words, &nodes, |b| dag_succs.get(&b).map(|s| s.iter().copied().collect()).unwrap_or_default());
        ExecOrder { block_count, words, rpo, topo, topo_vec, preds, dom, reach, dag_reach, loops, acyclic }
    }

    fn loc(bb: usize, stmt: usize) -> Location {
        Location { block: BasicBlock::from_usize(bb), statement_index: stmt }
    }

    #[test]
    fn loop_back_edge_orders_bottom_before_next_pass_top() {
        // bb0 (entry) -> bb1 (loop head / read) -> bb2 (loop bottom / repoint) -> bb1 (back-edge)
        //                                       -> bb3 (exit)
        let lp = NaturalLoop {
            head: BasicBlock::from_usize(1),
            blocks: BTreeSet::from([BasicBlock::from_usize(1), BasicBlock::from_usize(2)]),
            body_locs: BTreeSet::from([loc(1, 0), loc(2, 0)]),
            exits: BTreeSet::from([BasicBlock::from_usize(3)]),
            exit_at: BTreeSet::from([loc(3, 0)]),
            entry_bypass: Some(loc(1, 0)),
        };
        let order = from_graph(
            4,
            &[(0, 1), (1, 2), (2, 1), (1, 3)],
            &[(2, 1)],
            &[(0, 0), (0, 1), (0, 2), (0, 3), (1, 1), (1, 2), (1, 3), (2, 2), (3, 3)],
            &[0, 1, 2, 3],
            vec![lp],
        );
        assert!(order.acyclic);
        // Single-pass DAG order: top (bb1) before bottom (bb2), both before exit (bb3).
        assert!(order.before(loc(1, 0), loc(2, 0)));
        assert!(order.before(loc(2, 0), loc(3, 0)));
        // Full CFG reachability (with back-edge): bottom (bb2) reaches top (bb1)!
        assert!(order.strictly_can_reach(loc(2, 0), loc(1, 0)));
        assert!(order.strictly_can_reach(loc(2, 1), loc(2, 0)));
        // Acyclic reachability (same pass): bottom does NOT reach top.
        assert!(!order.strictly_acyclic_reaches(loc(2, 0), loc(1, 0)));
        // Between: bb2 runs between bb0 (init) and bb1 (next pass read).
        assert!(order.between(loc(0, 0), loc(2, 0), loc(1, 0)));
        // Dominance & loop membership.
        assert!(order.dominates(loc(1, 0), loc(2, 0)));
        assert!(!order.dominates(loc(2, 0), loc(1, 0)));
        assert!(order.in_loop(BasicBlock::from_usize(1), loc(2, 0)));
        assert!(order.before_loop(BasicBlock::from_usize(1), loc(0, 0)));
        assert!(!order.before_loop(BasicBlock::from_usize(1), loc(2, 0)));
        assert!(!order.before_loop(BasicBlock::from_usize(1), loc(3, 0)));
    }

    #[test]
    fn diamond_arms_are_apart_and_both_precede_continuation() {
        // bb0 (match) -> bb1 (arm 0) -> bb3 (continuation)
        //             -> bb2 (arm 1) -> bb3 (continuation)
        let order = from_graph(
            4,
            &[(0, 1), (0, 2), (1, 3), (2, 3)],
            &[],
            &[(0, 0), (0, 1), (0, 2), (0, 3), (1, 1), (2, 2), (3, 3)],
            &[0, 1, 2, 3],
            vec![],
        );
        // Arms are mutually exclusive.
        assert!(!order.can_reach(loc(1, 0), loc(2, 0)));
        assert!(!order.can_reach(loc(2, 0), loc(1, 0)));
        // Both arms strictly precede the continuation, independent of source rows.
        assert!(order.before(loc(1, 0), loc(3, 0)));
        assert!(order.before(loc(2, 0), loc(3, 0)));
        assert!(order.strictly_can_reach(loc(2, 0), loc(3, 0)));
        // Edge commits to its chosen arm.
        let edge_to_1 = SegmentPoint::Edge { from: loc(0, 0), to: loc(1, 0) };
        assert!(order.strictly_can_reach(edge_to_1, loc(1, 0)));
        assert!(!order.strictly_can_reach(edge_to_1, loc(2, 0)));
        assert!(order.strictly_can_reach(edge_to_1, loc(3, 0)));
        // Within-block phase ordering: Before < After.
        assert!(order.before(SegmentPoint::Before(loc(1, 0)), SegmentPoint::After(loc(1, 0))));
        assert!(order.strictly_can_reach(SegmentPoint::Before(loc(1, 0)), SegmentPoint::After(loc(1, 0))));
        assert!(!order.strictly_can_reach(SegmentPoint::After(loc(1, 0)), SegmentPoint::Before(loc(1, 0))));
    }
}
