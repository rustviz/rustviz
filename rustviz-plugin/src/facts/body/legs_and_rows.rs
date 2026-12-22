//! Stage 8 of `body_facts`: arm boundaries and legs, per-row snapshots and dead regions,
//! loop boundaries, conditional joins, segment/boundary points, and `BodyFacts` finalization.

use crate::facts::availability::EmptyCause;
use super::*;
use super::events::EventsData;
use super::holders::HoldersData;
use super::loans::LoansData;
use super::polonius::PoloniusData;
use super::setup::{BodyEnv, CallAndLenderFlags, ColumnsData};
use super::state::StateEval;

/// HIR conditional and labeled-block spans gathered for join analysis.
#[derive(Default)]
pub(super) struct BranchSpans<'hir> {
    pub(super) conditionals: Vec<&'hir rustc_hir::Expr<'hir>>,
    pub(super) labeled: BTreeSet<Span>,
}

/// Output of Stage 8a: branch entries, arm boundaries, leg maps, HIR branch spans,
/// per-location arm paths, and signature row snapshot.
pub(super) struct ArmsAndLegs<'tcx> {
    pub(super) branch_entries: rustc_data_structures::fx::FxIndexMap<rustc_hir::HirId, State>,
    pub(super) arm_boundaries: rustc_data_structures::fx::FxIndexMap<rustc_hir::HirId, BTreeMap<usize, ArmBoundaries>>,
    pub(super) legs: crate::facts::legs::LegMap<State>,
    pub(super) fieldless_arms: Vec<crate::facts::SourceArm>,
    pub(super) branch_spans: BranchSpans<'tcx>,
    pub(super) block_ends: BTreeSet<usize>,
    pub(super) completed: BTreeMap<usize, Vec<Location>>,
    pub(super) guard_edges: Vec<(SwitchEdge, rustc_hir::HirId, rustc_hir::HirId)>,
    pub(super) paths: BTreeMap<Location, Vec<crate::facts::SourceArm>>,
    pub(super) arm_row_entries: BTreeMap<usize, BTreeSet<Location>>,
    pub(super) arm_row_exits: BTreeMap<usize, BTreeSet<Location>>,
    pub(super) signature: Option<State>,
}

/// Output of Stage 8b: finalized row snapshots, dead-region metadata, constructed vecs,
/// effect sites, and iterator exhaustion releases.
pub(super) struct RowsAndDead {
    pub(super) out_rows: Vec<Row>,
    pub(super) run_lines: BTreeSet<usize>,
    pub(super) dead_blocks: BTreeSet<BasicBlock>,
    pub(super) dead_lines: BTreeSet<usize>,
    pub(super) dead_regions: Vec<crate::facts::notes::DeadRegion>,
    pub(super) partly_dead: Vec<crate::facts::notes::DeadRegion>,
    pub(super) normal_end_dead: bool,
    pub(super) let_else_stores: Vec<crate::facts::notes::LetElseStore>,
    pub(super) dead_arms: rustc_data_structures::fx::FxIndexMap<rustc_hir::HirId, BTreeSet<usize>>,
    pub(super) effect_sites: BTreeMap<Span, Vec<(BasicBlock, bool)>>,
    pub(super) exhaustion_releases: rustc_data_structures::fx::FxIndexMap<rustc_hir::HirId, Vec<IteratorRelease>>,
}

/// Final computed fields from Stage 8f ready for `BodyFacts` assembly in `body_facts`.
pub(super) struct FinalBodyExtras {
    pub(super) function_body_start: Option<(usize, usize)>,
    pub(super) value_flow: crate::facts::value_flow::ValueFlow,
    pub(super) leg_census: Option<crate::facts::legs::Census>,
    pub(super) checked_joins: Vec<(rustc_hir::HirId, crate::facts::notes::DeadCause)>,
    pub(super) constant_ref_holders: BTreeSet<PlaceId>,
}

/// Intermediate output of Stage 8d1 (`collect_conditional_join_region`) passed to Stage 8d2.
struct JoinRegion<'tcx> {
    id: rustc_hir::HirId,
    at: Location,
    span: Span,
    preds: Vec<Location>,
    incoming: Vec<Location>,
    input_arms: BTreeMap<Location, usize>,
    checked_only: bool,
    unshared: bool,
    state: State,
    tests: Vec<Span>,
    region: BTreeMap<Location, Vec<Location>>,
    entry: State,
    staged: Vec<(Place<'tcx>, Location)>,
}

/// Computes the enclosing drawn `SourceArm` paths for each location in `locations`.
fn arm_paths_for<'tcx>(
    env: &BodyEnv<'_, '_, 'tcx>,
    flags: &CallAndLenderFlags,
    cols: &ColumnsData<'tcx>,
    guard_edges: &[(SwitchEdge, rustc_hir::HirId, rustc_hir::HirId)],
    locations: &[Location],
) -> Vec<Vec<crate::facts::SourceArm>> {
    let tcx = env.tcx;
    let body = env.body;
    let checked = env.checked;
    let switches = env.switches;
    let dom = env.rt_body.basic_blocks.dominators();
    let exclusive_edges = &flags.exclusive_edges;
    let short_circuit_branches = &cols.short_circuit_branches;
    let runtime_blocks = |bb: BasicBlock| env.runtime_blocks(bb);
    let within = |loc: Location, targets: &BTreeSet<BasicBlock>| checked.contains(&loc.block)
        && runtime_blocks(loc.block).all(|block| targets.iter().any(|&target| dom.dominates(target, block)))
        && runtime_blocks(loc.block).next().is_some();
    locations.iter().map(|&loc| {
    let id = body.location_to_hir_id(loc);
    let mut arms = crate::facts::control::enclosing_arms_with(tcx, id, false, |branch| short_circuit_branches.contains(&branch));
    let mut record_edge = |edge: SwitchEdge, branch, index| {
        let on_edge = exclusive_edges.iter().find(|(candidate, _)| *candidate == edge)
            .is_some_and(|(_, targets)| within(loc, targets));
        if on_edge && !arms.iter().any(|arm| arm.branch == branch) {
            arms.push(crate::facts::SourceArm { branch, index });
        }
    };
    for switch in switches {
        let (Some(branch), Some(index)) = (switch.branch, switch.arm) else { continue };
        record_edge(switch.edge, branch, index);
    }
    for &(edge, branch, condition) in guard_edges {
        if id == condition || tcx.hir_parent_id_iter(id).any(|parent| parent == condition) {
            record_edge(edge, branch, 0);
        }
    }
    for (arm, targets) in &flags.entered_together {
        if within(loc, targets) && !arms.iter().any(|a| a.branch == arm.branch) { arms.push(*arm); }
    }
    arms

    }).collect()
}

/// Groups `locations` by equivalent enclosing `SourceArm` path.
fn leg_groups_for(
    locations: &[Location],
    paths: &[Vec<crate::facts::SourceArm>],
) -> Vec<(Vec<crate::facts::SourceArm>, Vec<Location>)> {
    let mut groups: Vec<(Vec<crate::facts::SourceArm>, Vec<Location>)> = Vec::new();
    for (&at, path) in locations.iter().zip(paths) {
        if let Some((_, points)) = groups.iter_mut().find(|(other, _)|
            crate::facts::table::same_arm_path(other, path))
        {
            points.push(at);
        } else {
            groups.push((path.clone(), vec![at]));
        }
    }
    groups

}

/// Stage 8a: collects `branch_entries`, `arm_boundaries`, control-flow `legs`,
/// HIR `branch_spans`, per-location arm paths, and the optional signature row snapshot.
pub(super) fn collect_arm_boundaries_and_legs<'e, 'a, 'bwf, 'tcx>(
    eval: &mut StateEval<'e, 'a, 'bwf, 'tcx>,
) -> ArmsAndLegs<'tcx> {
    let env = eval.env;
    let tcx = env.tcx;
    let body = env.body;
    let def_id = env.def_id;
    let cx = env.cx;
    let switches = env.switches;
    let checked = env.checked;
    let executes = env.executes;
    let dom = env.rt_body.basic_blocks.dominators();
    let doms = body.basic_blocks.dominators();
    let (flags, cols) = (eval.flags, eval.cols);
    let evs = &eval.loans_data.evs;
    let exec_order = &eval.loans_data.exec_order;
    let first_line = eval.lookups.first_line;
    let entries = &eval.lookups.entries;
    let executes_at = |block| env.executes_at(block);
    let ldom = |a: Location, b: Location| env.ldom(a, b);
    let runtime_blocks = |bb: BasicBlock| env.runtime_blocks(bb);
    let runtime_locations = |loc: Location| env.runtime_locations(loc);
    let executed_successors = |loc: Location| env.executed_successors(loc);
    let mut state_at = |exits: &[Location], after: bool, imaginary: bool, runtime: Option<&[Location]>,
                        adjacent: Option<&BTreeMap<Location, Location>>, point: Option<SegmentPoint>| -> State {
        eval.state_at(exits, after, imaginary, runtime, adjacent, point)
    };
    let _ = (executes, executes_at, runtime_locations, dom, doms, ldom, runtime_blocks);
    let mut branch_tests = rustc_data_structures::fx::FxIndexMap::<_, BTreeSet<_>>::default();
    for exit in switches {
        if let Some(branch) = exit.branch.filter(|_| checked.contains(&exit.edge.switch.block)) {
            branch_tests.entry(branch).or_default().insert(exit.edge.switch);
        }
    }
    let branch_entries: rustc_data_structures::fx::FxIndexMap<_, _> = branch_tests.into_iter().filter_map(|(branch, tests)| {
        // A guard or a short circuit can lower to more than one test. Only
        // use a test every other test of this conditional passes through.
        let first = tests.iter().copied().find(|&test| tests.iter().all(|&other| ldom(test, other)))?;
        Some((branch, state_at(&[first], false, false, None, None, None)))
    }).collect();
    let mut arm_boundaries = rustc_data_structures::fx::FxIndexMap::<_, BTreeMap<_, ArmBoundaries>>::default();
    let mut legs = crate::facts::legs::LegMap::default();
    let fieldless_arms: Vec<_> = evs.values().flatten().filter_map(|e| {
        let place = e.fieldless_operand.as_ref()?;
        if !e.end_places.contains(place) { return None; }
        crate::facts::control::entered(&switches, SwitchEdge { switch: e.location, successor: e.occurrence.successor?.block })
    }).collect();
    let mut arm_edges: Vec<_> = switches.iter().filter_map(|exit| {
        let arm = crate::facts::SourceArm { branch: exit.branch?, index: exit.arm? };
        let edge = exit.edge;
        executed_successors(edge.switch).contains(&edge.successor.start_location())
            .then_some((arm, edge.switch, edge.successor))
    }).collect();
    // An irrefutable match candidate can commit directly, before any
    // switch. Its FalseEdge's imaginary successor still goes through the
    // other candidates for borrow checking.
    let candidate_entries = body.basic_blocks.iter_enumerated().filter_map(|(block, data)| {
        let TerminatorKind::FalseEdge { real_target, .. } = data.terminator().kind else { return None };
        let at = body.terminator_loc(block);
        let arm = crate::facts::control::candidate(tcx, body, at)?;
        // A switch can already have entered the same candidate. In
        // that case the real target may also be a loop header with a
        // backedge, which is not another entry into the arm.
        if arm_edges.iter().any(|&(source, _, target)| source == arm && doms.dominates(target, block)) {
            return None;
        }
        executed_successors(at).contains(&real_target.start_location()).then_some((arm, at, real_target))
    }).collect::<Vec<_>>();
    arm_edges.extend(candidate_entries);
    let mut arm_entries = rustc_data_structures::fx::FxIndexMap::<_, BTreeMap<_, BTreeSet<_>>>::default();
    for &(arm, from, block) in &arm_edges {
        arm_entries.entry(arm.branch).or_default().entry(arm.index).or_default().insert(block.start_location());
        legs.branch(arm.branch).arms.entry(arm.index).or_default().entries.push(SegmentPoint::Edge {
            from, to: block.start_location(),
        });
    }
    let executing_arms: rustc_data_structures::fx::FxHashSet<_> =
        arm_edges.iter().map(|(arm, _, _)| (arm.branch, arm.index)).collect();
    // An arm skipped at runtime still has borrow-checker boundaries.
    // Keep each arm on its own incoming edges.
    for switch in switches {
        let (Some(branch), Some(index)) = (switch.branch, switch.arm) else { continue };
        let edge = switch.edge;
        if checked.contains(&edge.switch.block) && checked.contains(&edge.successor)
            && !executing_arms.contains(&(branch, index))
        {
            arm_entries.entry(branch).or_default().entry(index).or_default().insert(edge.successor.start_location());
            legs.branch(branch).arms.entry(index).or_default().entries.push(SegmentPoint::Edge {
                from: edge.switch, to: edge.successor.start_location(),
            });
        }
    }
    for (branch, arms) in arm_entries {
        for (arm, entries) in arms {
            let boundaries = arm_boundaries.entry(branch).or_default().entry(arm).or_default();
            // Every incoming edge must enter this arm. In a short circuit
            // the same arm can be reached directly and through cleanup.
            if entries.iter().all(|entry| {
                let incoming = crate::facts::rows::real_predecessors(body, entry.block);
                crate::facts::control::common_entry(tcx, &switches, body, entry.block, &incoming)
                    == Some(crate::facts::SourceArm { branch, index: arm })
            }) {
                let entries: Vec<_> = entries.into_iter().collect();
                // The switch can enter through StorageDead statements for
                // the test. The first substantive instruction bounds the
                // connector where we can still show the arm's entry state.
                let first_effects: Vec<_> = entries.iter().map(|entry| {
                    let block = &body[entry.block];
                    let statement_index = block.statements.iter().position(|st| !matches!(
                        st.kind, StatementKind::StorageLive(_) | StatementKind::StorageDead(_) | StatementKind::Nop
                    )).unwrap_or(block.statements.len());
                    Location { block: entry.block, statement_index }
                }).collect();
                boundaries.entry_row = first_effects.iter().map(|&at| cx.row_of(at)).min();
                boundaries.entry = Some(state_at(&entries, false, false, None, None, None));
                if let Some(row) = boundaries.entry_row.filter(|&row| first_effects.iter().all(|&at|
                    cx.rows.row.get(&at) == Some(&row) && executes_at(at.block)))
                {
                    boundaries.row_entry = Some((row, state_at(&first_effects, false, false, None, None, None)));
                }
            } else {
                // A bypass can enter a block shared with the body that
                // executed the other arm. The block's entry cell would
                // combine them. Read the selected switch edge itself.
                let mut edges = switches.iter().filter(|switch| {
                    switch.branch == Some(branch) && switch.arm == Some(arm)
                        && entries.contains(&switch.edge.successor.start_location())
                }).map(|switch| switch.edge);
                if let Some(edge) = edges.next().filter(|_| edges.next().is_none()) {
                    let to = edge.successor.start_location();
                    let point = SegmentPoint::Edge { from: edge.switch, to };
                    boundaries.entry = Some(state_at(&[edge.switch], true, false, None, None, Some(point)));
                }
            }
        }
    }
    // lv3: each arm's state on the real edge into its own first block
    // (`ArmBoundaries::real_entry`): a match's dispatch `FalseEdge` to its
    // real target, else the switch's own edge into the arm. A switch edge
    // into a block that only dispatches follows that block's real edge.
    {
        let only_dispatch = |block: BasicBlock| match body[block].terminator().kind {
            TerminatorKind::FalseEdge { real_target, .. } if body[block].statements.is_empty() => Some(real_target),
            _ => None,
        };
        let mut real_edges = rustc_data_structures::fx::FxIndexMap::<(rustc_hir::HirId, usize), BTreeSet<(Location, Location)>>::default();
        for (block, data) in body.basic_blocks.iter_enumerated() {
            let TerminatorKind::FalseEdge { real_target, .. } = data.terminator().kind else { continue };
            let at = body.terminator_loc(block);
            if !checked.contains(&block) { continue; }
            if let Some(arm) = crate::facts::control::dispatch_arm(tcx, body, at) {
                real_edges.entry((arm.branch, arm.index)).or_default().insert((at, real_target.start_location()));
            }
        }
        let dispatched: rustc_data_structures::fx::FxHashSet<(rustc_hir::HirId, usize)> = real_edges.keys().copied().collect();
        // (Only the branch's first test, the one every other test of it
        // comes after: a let chain's or `&&`'s later test commits to the
        // arm after code its lane already draws from the fork, and the
        // edge into the arm's block is no state the slant stands for.)
        let tests_of = |branch: rustc_hir::HirId| switches.iter().filter(|x| x.branch == Some(branch) && checked.contains(&x.edge.switch.block))
            .map(|x| x.edge.switch).collect::<BTreeSet<_>>();
        for exit in switches {
            let (Some(branch), Some(index)) = (exit.branch, exit.arm) else { continue };
            if dispatched.contains(&(branch, index)) || !checked.contains(&exit.edge.switch.block) { continue; }
            if !tests_of(branch).iter().all(|&other| ldom(exit.edge.switch, other)) { continue; }
            let (mut from, mut to) = (exit.edge.switch, exit.edge.successor);
            while let Some(real) = only_dispatch(to) { (from, to) = (body.terminator_loc(to), real); }
            real_edges.entry((branch, index)).or_default().insert((from, to.start_location()));
        }
        for ((branch, index), edges) in real_edges {
            let [(from, to)] = edges.into_iter().collect::<Vec<_>>()[..] else { continue };
            if crate::facts::control::arm_has_or_pattern(tcx, crate::facts::SourceArm { branch, index })
                || crate::facts::control::desugared_match(tcx, branch) { continue; }
            let Some(bounds) = arm_boundaries.get_mut(&branch).and_then(|arms| arms.get_mut(&index)) else { continue };
            bounds.real_entry = Some(state_at(&[from], true, false, None, None, Some(SegmentPoint::Edge { from, to })));
            // (The loans the arm's own code issues: in a block the arm's
            // first block dominates, its bindings' and guard's.)
            bounds.real_entry_own = env.bwf.borrow_set.location_map().iter().enumerate()
                .filter(|(_, (at, _))| doms.dominates(to.block, at.block)).map(|(i, _)| i).collect();
        }
    }
    use rustc_hir::{intravisit, Expr, ExprKind};
    #[derive(Default)]
    struct BranchSpans<'hir> {
        conditionals: Vec<&'hir Expr<'hir>>,
        labeled: BTreeSet<Span>,
    }
    impl<'hir> intravisit::Visitor<'hir> for BranchSpans<'hir> {
        fn visit_expr(&mut self, expr: &'hir Expr<'hir>) {
            if matches!(expr.kind, ExprKind::If(..) | ExprKind::Match(_, _, rustc_hir::MatchSource::Normal) | ExprKind::Block(_, Some(_)))
                && !expr.span.from_expansion()
            {
                self.conditionals.push(expr);
            }
            if matches!(expr.kind, ExprKind::Block(_, Some(_))) && !expr.span.from_expansion() {
                self.labeled.insert(expr.span);
            }
            intravisit::walk_expr(self, expr);
        }
    }
    let mut branch_spans = BranchSpans::default();
    if let Some(hir) = def_id.as_local().and_then(|id| tcx.hir_maybe_body_owned_by(id)) {
        intravisit::Visitor::visit_expr(&mut branch_spans, hir.value);
    }
    // A straight line meets the next row on its incoming CFG edges. At
    // a join those can come from several rows, even if the closing row
    // itself only contains the last arm's StorageDead.
    // The MIR source scopes retain the lexical blocks of the code they
    // contain. After a block ends, the straight segment belongs to the
    // continuing path, not to the last operation of the arm just drawn.
    let mut block_ends = BTreeSet::new();
    let mut visited = std::collections::HashSet::new();
    for &loc in cx.rows.row.keys() {
        let id = body.location_to_hir_id(loc);
        for (id, node) in std::iter::once((id, tcx.hir_node(id))).chain(tcx.hir_parent_iter(id)) {
            if !visited.insert(id) { break; }
            if let rustc_hir::Node::Block(block) = node {
                // (A block written in the source, ending in `}`: not one
                // lowering makes up, as for a destructuring assignment
                // `Pair { a: x, b: y } = r;`, which ends no scope there.)
                let braced = tcx.sess.source_map().span_to_snippet(block.span).is_ok_and(|t| t.trim_end().ends_with('}'));
                if !block.span.from_expansion() && braced { block_ends.insert(cx.r.line_hi(block.span)); }
            }
        }
    }
    // A successful let has a point of its own before the enclosing arm's
    // scope ends. rustc emits a ForLet read of the initialized binding,
    // including after the successful branch of `?`. The next source row
    // may instead join a path that skipped the entire declaration.
    let mut completed = BTreeMap::<usize, Vec<Location>>::new();
    for &loc in cx.rows.row.keys() {
        let data = &body.basic_blocks[loc.block];
        let Some(StatementKind::FakeRead(read)) = data.statements.get(loc.statement_index).map(|s| &s.kind) else { continue };
        if !matches!(read.0, rustc_middle::mir::FakeReadCause::ForLet(None)) { continue; }
        let Some(local) = read.1.as_local() else { continue };
        let Some(binding) = body.local_decls[local].source_info.scope.lint_root(&body.source_scopes) else { continue };
        if cx.names.declarations.get(&binding) != Some(&local) { continue; }
        let Some((_, rustc_hir::Node::LetStmt(ls))) = tcx.hir_parent_iter(binding).next() else { continue };
        let Some(init) = ls.init else { continue };
        if ls.span.from_expansion() { continue; }
        let end = cx.r.line_hi(ls.span);
        if cx.r.line_lo(ls.span) == end && !matches!(init.kind, rustc_hir::ExprKind::Match(_, _, rustc_hir::MatchSource::TryDesugar(_))) {
            continue;
        }
        // Only the boundary between statements on separate rows has a
        // segment of its own. An enclosing block ending here is a join.
        let Some(block) = tcx.hir_parent_iter(ls.hir_id).find_map(|(_, n)| match n {
            rustc_hir::Node::Block(b) => Some(b), _ => None,
        }) else { continue };
        if cx.r.line_hi(block.span) == end || block.stmts.iter().any(|s| s.span.lo() >= ls.span.hi() && cx.r.line_lo(s.span) == end)
            || block.expr.is_some_and(|e| e.span.lo() >= ls.span.hi() && cx.r.line_lo(e.span) == end) { continue; }
        // Follow the normal completion of this statement, including its
        // temporary destructors. Stop on its side of the edge: the next
        // block may also be reached by a path that skipped the binding.
        let mut work = vec![loc];
        let mut seen = BTreeSet::new();
        while let Some(at) = work.pop() {
            if !seen.insert(at) { continue; }
            for next in cx.r.real_succs(at) {
                if ls.span.contains(body.source_info(next).span.source_callsite()) {
                    work.push(next);
                } else {
                    completed.entry(end).or_default().push(at);
                }
            }
        }
    }
    // A let-chain can execute another operand after a test whose other
    // edge enters the else arm. The drawing places that evaluation on
    // the continuing leg, even when a later test ends up taking the else.
    let guard_edges: Vec<_> = switches.iter().filter_map(|s| {
        let branch = s.branch?;
        let rustc_hir::Node::Expr(expr) = tcx.hir_node(branch) else { return None };
        let ExprKind::If(cond, ..) = expr.kind else { return None };
        (s.arm.is_none() && switches.iter().any(|other|
            other.edge.switch == s.edge.switch && other.branch == Some(branch) && other.arm == Some(1)))
            .then_some((s.edge, branch, cond.hir_id))
    }).collect();
    let arm_paths = |locations: &[Location]| arm_paths_for(env, flags, cols, &guard_edges, locations);
    let leg_groups = |locations: &[Location], paths: &[Vec<crate::facts::SourceArm>]| {
        let mut groups: Vec<(Vec<crate::facts::SourceArm>, Vec<Location>)> = Vec::new();
        for (&at, path) in locations.iter().zip(paths) {
            if let Some((_, points)) = groups.iter_mut().find(|(other, _)|
                crate::facts::table::same_arm_path(other, path))
            {
                points.push(at);
            } else {
                groups.push((path.clone(), vec![at]));
            }
        }
        groups
    };
    // RowModel's common snapshot omits exits which jump past the next
    // displayed row. An arm still needs the side of the row on its own
    // path, including edges crossing between arms on the same source row.
    let paths: BTreeMap<_, _> = cx.rows.row.keys().copied()
        .zip(arm_paths(&cx.rows.row.keys().copied().collect::<Vec<_>>())).collect();
    let mut arm_row_entries = BTreeMap::<_, BTreeSet<_>>::new();
    let mut arm_row_exits = BTreeMap::<_, BTreeSet<_>>::new();
    for (&from, &line) in &cx.rows.row {
        for to in executed_successors(from) {
            let Some(&next) = cx.rows.row.get(&to) else { continue };
            let (source, target) = (&paths[&from], &paths[&to]);
            let enters = source.len() < target.len() && source.iter().all(|arm| target.contains(arm));
            let leaves = target.len() < source.len() && target.iter().all(|arm| source.contains(arm));
            let forward = exec_order.strictly_acyclic_reaches(from, to);
            if !target.is_empty() && (line != next && forward || line == next && enters)
                && !cx.rows.exit_only.contains(&to)
            {
                arm_row_entries.entry(next).or_default().insert(to);
            }
            if !source.is_empty() && (line != next && forward || line == next && leaves)
                && !cx.rows.exit_only.contains(&from)
            {
                arm_row_exits.entry(line).or_default().insert(from);
            }
        }
    }
    // The signature row has no MIR of its own. The parameters (and their
    // field columns) already hold their values there: the state at the
    // body's start, restricted to the places that have a value.
    let signature = (!cx.rows.row.values().any(|&line| line == first_line) && !entries.contains_key(&first_line)
        && cx.row_of(Location::START) > first_line).then(|| {
        let mut st = state_at(&[Location::START], false, false, None, None, None);
        st.state.retain(|_, init| init.definitely_present());
        st.synthetic.retain(|_, cell| cell.init.has_value());
        st
    }).filter(|st| !st.state.is_empty());

    let _ = leg_groups;
    let branch_spans = self::BranchSpans {
        conditionals: branch_spans.conditionals,
        labeled: branch_spans.labeled,
    };
    ArmsAndLegs {
        branch_entries,
        arm_boundaries,
        legs,
        fieldless_arms,
        branch_spans,
        block_ends,
        completed,
        guard_edges,
        paths,
        arm_row_entries,
        arm_row_exits,
        signature,
    }
}

/// Stage 8b: builds per-line `Row` snapshots (including leg snapshots and partial drops),
/// attaches events, computes dead/partly-dead regions, `dead_arms`,
/// `effect_sites`, and iterator `exhaustion_releases`.
pub(super) fn build_out_rows_and_dead_regions<'e, 'a, 'bwf, 'tcx>(
    eval: &mut StateEval<'e, 'a, 'bwf, 'tcx>,
    arms: &mut ArmsAndLegs<'tcx>,
    mut evs: BTreeMap<usize, Vec<Ev>>,
    scope_partials: &mut BTreeMap<usize, Vec<(Option<Span>, PlaceId, PartialDrop)>>,
    forward_edges: &mut BTreeMap<usize, Vec<(Location, Location, usize)>>,
    scoped_entries: &mut BTreeMap<usize, BTreeMap<(Local, String), Vec<Location>>>,
    notes: &mut Vec<String>,
) -> RowsAndDead {
    let env = eval.env;
    let flags = eval.flags;
    let cols = eval.cols;
    let tcx = env.tcx;
    let bwf = env.bwf;
    let body = env.body;
    let def_id = env.def_id;
    let cx = env.cx;
    let switches = env.switches;
    let runs = env.runs;
    let checked = env.checked;
    let for_loops = &eval.pol_data.for_loops;
    let exec_order = &eval.loans_data.exec_order;
    let source_slots = eval.source_slots;
    let iterators = &eval.holders_data.iterators;
    let first_line = eval.lookups.first_line;
    let last_line = eval.lookups.last_line;
    let entries = &eval.lookups.entries;
    let signature = arms.signature.take();
    let block_ends = &arms.block_ends;
    let completed = &arms.completed;
    let paths = &arms.paths;
    let arm_row_entries = &mut arms.arm_row_entries;
    let arm_row_exits = &mut arms.arm_row_exits;
    let guard_edges = &arms.guard_edges;
    let executes_at = |block| env.executes_at(block);
    let ldom = |a: Location, b: Location| env.ldom(a, b);
    let executed_successors = |loc: Location| env.executed_successors(loc);
    let arm_paths = |locations: &[Location]| arm_paths_for(env, flags, cols, guard_edges, locations);
    let leg_groups = |locations: &[Location], paths: &[Vec<crate::facts::SourceArm>]| leg_groups_for(locations, paths);
    let mut state_at = |exits: &[Location], after: bool, imaginary: bool, runtime: Option<&[Location]>,
                        adjacent: Option<&BTreeMap<Location, Location>>, point: Option<SegmentPoint>| -> State {
        eval.state_at(exits, after, imaginary, runtime, adjacent, point)
    };
    let _ = (bwf, for_loops, source_slots, iterators, paths, ldom, &mut *notes);
    let mut out_rows: Vec<Row> = Vec::new();
    let mut lines: BTreeSet<usize> = cx.rows.row.values().copied().collect();
    if signature.is_some() { lines.insert(first_line); }
    lines.extend(evs.keys().copied());
    lines.extend(scope_partials.keys().copied());
    lines.extend(block_ends.iter().copied());
    lines.extend(completed.keys().copied());
    for line in lines.into_iter().filter(|l| *l >= first_line && *l <= last_line) {
        let mut row = Row { line, partial_drops: scope_partials.remove(&line).unwrap_or_default(), ..Default::default() };
        if let Some(exits) = cx.rows.exits.get(&line) {
            row.after = state_at(exits, true, false, None, None, None);
            row.provenance_points = exits.iter().flat_map(|&at| executed_successors(at)).collect();
            row.arm_paths = arm_paths(exits);
            row.leg_exits = leg_groups(exits, &row.arm_paths).into_iter()
                .filter(|(path, _)| path.is_empty() && row.arm_paths.iter().any(|other| !other.is_empty()))
                .map(|(path, points)| (path, state_at(&points, true, false, None, None, None))).collect();
            if let [exit] = exits.as_slice() {
                if let [next] = cx.r.real_succs(*exit).as_slice() {
                    let next_line = cx.row_of(*next);
                    if next_line != line && exec_order.strictly_acyclic_reaches(*exit, *next)
                        && (next.block == exit.block || crate::facts::graph::incoming(body, next.block).len() == 1)
                    {
                        row.continues_to = Some(next_line);
                    }
                }
            }
        }
        if let Some(st) = signature.as_ref().filter(|_| line == first_line) {
            row.after = st.clone();
            row.provenance_points = vec![Location::START];
            row.arm_paths = arm_paths(&[Location::START]);
        }
        row.block_end = block_ends.contains(&line);
        // Code that runs on the row only leaves it by a jump (`break k;`,
        // `return i;`, `continue;`): every way out goes past the next row
        // the paths come into, so the line drawn below the row is on the
        // other paths, which skip it (Q3).
        if let Some(exits) = cx.rows.exits.get(&line) {
            let next = entries.range(line + 1..).next().map(|(r, _)| *r);
            let succs: Vec<Location> = exits.iter().filter(|e| runs.contains(&e.block)).flat_map(|e| cx.r.real_succs(*e)).collect();
            row.jumps = next.is_some() && !succs.is_empty() && succs.iter().all(|s| {
                cx.rows.exit_only.contains(s) || cx.rows.early_exit.contains_key(s)
                    || cx.rows.row.get(s).is_some_and(|r| next.is_some_and(|n| *r > n))
            });
        }
        if let Some(points) = completed.get(&line) {
            row.after = state_at(points, true, false, None, None, None);
            row.provenance_points = points.iter().flat_map(|&at| executed_successors(at)).collect();
            #[cfg(test)]
            { row.completed_let = true; }
        }
        if let Some(locs) = entries.get(&line) {
            let locs: Vec<_> = locs.iter().copied().collect();
            row.before = Some(state_at(&locs, false, false, None, None, None));
            row.before_arm_paths = arm_paths(&locs);
            row.leg_entries = leg_groups(&locs, &row.before_arm_paths).into_iter()
                .filter(|(path, _)| path.is_empty() && row.before_arm_paths.iter().any(|other| !other.is_empty()))
                .map(|(path, points)| (path, state_at(&points, false, false, None, None, None))).collect();
        }
        for (positions, sides, after) in [
            (&mut *arm_row_entries, &mut row.leg_entries, false),
            (&mut *arm_row_exits, &mut row.leg_exits, true),
        ] {
            let positions: Vec<_> = positions.remove(&line).into_iter().flatten().collect();
            let position_paths: Vec<_> = positions.iter().map(|pos| paths[pos].clone()).collect();
            sides.extend(leg_groups(&positions, &position_paths).into_iter().map(|(path, points)| {
                (path, state_at(&points, after, false, None, None, None))
            }));
        }
        if let Some(edges) = forward_edges.remove(&line) {
            // A shared row can leave by several edges. A connector into
            // the next row must only describe the edges on its own leg.
            for (from, to, next) in edges {
                let mut paths = arm_paths(&[from, to]).into_iter();
                let (source, target) = (paths.next().unwrap(), paths.next().unwrap());
                let point = SegmentPoint::Edge { from, to };
                let state = state_at(&[from], true, false, None, None, Some(point));
                row.arm_continuations.entry(next).or_default().push(RowContinuation { from: source, to: target, state });
            }
        }
        if let Some(before) = &row.before {
            for ((local, column), points) in scoped_entries.remove(&line).into_iter().flatten() {
                if before.locals.get(&column) != Some(&Some(local))
                    || before.cause.get(&column) != Some(&EmptyCause::Unassigned)
                    || row.after.locals.contains_key(&column)
                {
                    continue;
                }
                let scoped = state_at(&points, false, false, None, None, None);
                if scoped.locals.get(&column) == Some(&Some(local)) {
                    row.before_scope_end.insert(column, scoped);
                }
            }
        }
        if let Some(specs) = cx.rows.arms.get(&line) {
            for s in specs {
                row.arms.push(Arm {
                    branch: s.branch,
                    arm: s.arm,
                    parent: s.parent,
                    col_lo: s.col_lo,
                    col_hi: s.col_hi,
                    edge: s.edge,
                    after: state_at(&s.exits, true, false, None, None, None),
                });
            }
        }
        let mut fs = evs.remove(&line).unwrap_or_default();
        fs.sort_by_key(|e| e.order);
        // Only the same fact from the same MIR location is a duplicate (two
        // evaluations of one argument are two events), on the same exit site
        // (a drop two early exits share is one event per exit).
        // and edge. Distinct successors can have the same display coordinates.
        fs.dedup_by(|a, b| a.same_occurrence(b));
        row.facts = fs;
        out_rows.push(row);
    }
    for (line, fs) in evs {
        notes.push(format!("{} facts on row {} outside the body's rows", fs.len(), line));
    }
    // A line can have contributions from several paths. Only mark it
    // unreachable if none of its MIR locations execute.
    let mut run_lines: BTreeSet<usize> = cx.rows.row.iter().filter(|(l, _)| executes_at(l.block)).map(|(_, r)| *r).collect();
    // vfix8: a loop's back edge that runs jumps back at the loop's closing
    // `}`: its `goto` (to a block that dominates it) spans the whole loop,
    // and the drawing shows the jump there (the loop's end mark). The row
    // model puts a jump on the row its path had reached (`is_jump`), so
    // without this the closing row can appear unreachable.
    {
        let dominators = body.basic_blocks.dominators();
        run_lines.extend(body.basic_blocks.iter_enumerated()
            .filter(|(bb, data)| !data.is_cleanup && executes_at(*bb))
            .filter(|(bb, data)| matches!(data.terminator().kind, TerminatorKind::Goto { target } if dominators.dominates(target, *bb)))
            .map(|(bb, _)| cx.r.line_hi(cx.r.span_of(body.terminator_loc(bb)))));
    }
    // geoX (M3): the body's one dead-region set. The blocks the borrow
    // checker reaches only along imaginary edges are outside
    // the normal CFG. Keep both successors of a literal switch.
    let dead_blocks: BTreeSet<BasicBlock> = checked.iter().copied()
        .filter(|&b| !executes_at(b) && !body.basic_blocks[b].is_cleanup).collect();
    let dead_lines: BTreeSet<usize> = cx.rows.row.iter()
        .filter(|(l, r)| dead_blocks.contains(&l.block) && !run_lines.contains(*r))
        .map(|(_, r)| *r)
        .filter(|r| *r >= first_line && *r <= last_line)
        .collect();
    let mut dead_regions = crate::facts::notes::dead_regions(tcx, body, &checked, &dead_blocks, &cx.rows.row, &dead_lines, &run_lines,
        &|span| cx.r.line_lo(span));
    // vfix7: the code inside those regions that no path reaches even in
    // the borrow checker's CFG (after a diverging expression): not in this
    // body at all, so the borrow checker doesn't check it. From the MIR as
    // built, before `SimplifyCfg` removed it.
    let unreachable_lines: BTreeSet<usize> = crate::facts::notes::unreachable_built_spans(def_id.expect_local()).into_iter()
        .map(|span| cx.r.line_lo(span))
        .filter(|r| *r >= first_line && *r <= last_line)
        .collect();
    let code_rows: BTreeSet<usize> = cx.rows.row.values().copied().collect();
    // Code removed by SimplifyCfg may have no borrowck block at all (a
    // `let` after an unconditional break). Keep its built-MIR evidence as
    // a region too, rather than only annotating existing checked regions.
    for &row in &unreachable_lines {
        if !run_lines.contains(&row) && !dead_regions.iter().any(|r| (r.rows.0..=r.rows.1).contains(&row)) {
            dead_regions.push(crate::facts::notes::DeadRegion {
                rows: (row, row), cause: crate::facts::notes::DeadCause::Unreachable, unreachable: Vec::new(),
            });
        }
    }
    dead_regions.sort_by_key(|r| r.rows);
    crate::facts::notes::with_unreachable(&mut dead_regions, &unreachable_lines, &code_rows);
    // lfI (K13): the rows where such blocks share the row with code that
    // runs: each row its own region (a run line between two splits them).
    // (Code the student wrote that does something: an assignment or a
    // call, not a macro's own test nor the jump of an implicit `else`.)
    let does_something = |l: &Location| match body.basic_blocks[l.block].statements.get(l.statement_index) {
        // (An implicit `else`'s `()` value is no code.)
        Some(st) => matches!(&st.kind, StatementKind::Assign(a) if !a.0.ty(body, tcx).ty.is_unit()) && !st.source_info.span.from_expansion(),
        None => matches!(body.basic_blocks[l.block].terminator().kind, TerminatorKind::Call { .. })
            && !body.basic_blocks[l.block].terminator().source_info.span.from_expansion(),
    };
    let partly_dead_lines: BTreeSet<usize> = cx.rows.row.iter()
        .filter(|(l, r)| dead_blocks.contains(&l.block) && run_lines.contains(*r) && does_something(l))
        .map(|(_, r)| *r)
        .filter(|r| *r >= first_line && *r <= last_line)
        .collect();
    let mut partly_dead = crate::facts::notes::dead_regions(tcx, body, &checked, &dead_blocks, &cx.rows.row, &partly_dead_lines, &partly_dead_lines,
        &|span| cx.r.line_lo(span)).into_iter().flat_map(|r| (r.rows.0..=r.rows.1).filter(|row| partly_dead_lines.contains(row))
            .map(move |row| crate::facts::notes::DeadRegion { rows: (row, row), cause: r.cause, unreachable: Vec::new() }).collect::<Vec<_>>()).collect::<Vec<_>>();
    crate::facts::notes::with_unreachable(&mut partly_dead, &unreachable_lines, &code_rows);
    // (The code of the body's last statement or tail, as MIR spans place it:
    // with some, all on blocks that never run, the normal end never runs.
    // An always-taken `return` leaves first.)
    let normal_end_dead = body.source.def_id().as_local().and_then(|local| tcx.hir_maybe_body_owned_by(local)).and_then(|hir| {
        let rustc_hir::ExprKind::Block(block, _) = hir.value.kind else { return None };
        let last = block.expr.map(|e| e.span).or_else(|| block.stmts.last().map(|s| s.span))?;
        let sites: Vec<BasicBlock> = body.basic_blocks.iter_enumerated().filter(|(_, data)| !data.is_cleanup).flat_map(|(bb, data)|
            data.statements.iter().map(|st| st.source_info.span).chain(std::iter::once(data.terminator().source_info.span))
                .filter(|span| !span.from_expansion() && last.contains(*span)).map(move |_| bb)).collect();
        Some(!sites.is_empty() && sites.iter().all(|bb| dead_blocks.contains(bb)))
    }).unwrap_or(false);
    // (A `let … else` binding's store, on the path where its pattern matched.)
    let let_else_stores = cx.rows.row.iter().filter(|(l, _)| executes_at(l.block) && cx.r.let_else_end(**l).is_some())
        .filter_map(|(&at, &row)| {
            let StatementKind::Assign(a) = &body.basic_blocks[at.block].statements.get(at.statement_index)?.kind else { return None };
            let pattern_row = cx.r.line_lo(body.source_info(at).span);
            Some(crate::facts::notes::LetElseStore { at, local: a.0.local, row, pattern_row })
        }).collect();
    let mut arm_runs = rustc_data_structures::fx::FxIndexMap::<_, BTreeMap<_, bool>>::default();
    for switch in switches {
        let (Some(branch), Some(arm)) = (switch.branch, switch.arm) else { continue };
        if !checked.contains(&switch.edge.switch.block) { continue; }
        let runs = executed_successors(switch.edge.switch).contains(&switch.edge.successor.start_location());
        *arm_runs.entry(branch).or_default().entry(arm).or_default() |= runs;
    }
    // A drawn match leg also contains the guard's effects. Its body can
    // be unreachable even though the guard evaluates and mutates a place.
    for (&branch, arms) in &mut arm_runs {
        let rustc_hir::Node::Expr(expr) = tcx.hir_node(branch) else { continue };
        let rustc_hir::ExprKind::Match(_, source_arms, _) = expr.kind else { continue };
        for (&index, runs) in arms.iter_mut().filter(|(_, runs)| !**runs) {
            let Some(arm) = source_arms.get(index) else { continue };
            let Some(guard) = arm.guard else { continue };
            let span = guard.span.with_parent(None);
            *runs = cx.rows.row.keys().any(|&loc| executes_at(loc.block)
                && span.contains(body.source_info(loc).span.source_callsite().with_parent(None)));
        }
    }
    let dead_arms = arm_runs.into_iter().map(|(branch, arms)| {
        (branch, arms.into_iter().filter_map(|(arm, runs)| (!runs).then_some(arm)).collect())
    }).collect();
    let mut effect_sites = BTreeMap::<_, Vec<_>>::new();
    for &bb in runs {
        let data = &body.basic_blocks[bb];
        if data.is_cleanup { continue; }
        let runs = executes_at(bb);
        let mut add = |span: Span| effect_sites.entry(span.with_parent(None)).or_default().push((bb, runs));
        for statement in &data.statements {
            if matches!(statement.kind, StatementKind::Assign(_)) {
                add(statement.source_info.span);
            }
        }
        let term = data.terminator();
        if matches!(term.kind, TerminatorKind::Call { .. }) {
            add(term.source_info.span);
        }
    }
    // The desugared `None` edge can release the iterator's loan before
    // the loop cleanup edge. Keep each of those inputs and outputs.
    let mut exhaustion_releases = rustc_data_structures::fx::FxIndexMap::<_, Vec<_>>::default();
    for end in out_rows.iter().flat_map(|row| &row.facts) {
        let Fact::BorrowEnd { loan, .. } = end.fact else { continue };
        if end.drop_route != DropRoute::Normal { continue; }
        let Some(to) = end.occurrence.successor else { continue };
        let from = end.occurrence.at;
        if !executed_successors(from).contains(&to) { continue; }
        let Some(target) = crate::facts::iterator_exhaustion(tcx, body, to) else { continue };
        let mut decision = from;
        let mut seen = BTreeSet::new();
        // The None candidate can have its own false-edge block between
        // the switch and the desugared break. Follow its real input.
        while decision.statement_index == 0 && seen.insert(decision)
            && body[decision.block].statements.is_empty()
            && matches!(body[decision.block].terminator().kind, TerminatorKind::Goto { .. } | TerminatorKind::FalseEdge { .. })
        {
            let predecessors = crate::facts::rows::real_predecessors(body, decision.block);
            let Some(&parent) = predecessors.first().filter(|_| predecessors.len() == 1) else { break };
            decision = body.terminator_loc(parent);
        }
        let result = source_slots.discriminant_input(decision).and_then(|(_, place)| place.as_local());
        let mut candidates = for_loops.iter().filter(|it| iterators.contains(&it.storage) && ldom(it.next, from)
            && (result == Some(it.result) || end.end_places.iter().any(|slot|
                slot.local == it.storage.index() && slot.projection.is_empty())));
        let Some(iterator) = candidates.next().filter(|_| candidates.next().is_none()) else { continue };
        let storage = PlaceId::new(tcx, Place::from(iterator.storage));
        let mut input = state_at(&[from], false, false, None, None, Some(SegmentPoint::Before(from)));
        let mut output = state_at(&[from], true, false, None, None, Some(SegmentPoint::Edge { from, to }));
        let Some((mut before, after)) = input.synthetic.remove(&storage).zip(output.synthetic.remove(&storage)) else { continue };
        #[cfg(test)]
        let mut input_at = from;
        if iterator.slice_iter && before.init == crate::facts::table::Init::Own
            && !before.holds.contains(&loan) && end.end_places.is_empty() {
            // If both body legs break, taking the receiver for `next`
            // can be the iterator storage's last use. The result can
            // carry that loan to the discriminant instead.
            let mut receipts = bwf.borrow_set.location_map().iter().filter_map(|(&at, borrow)| {
                (at.block == iterator.next.block && at.statement_index < iterator.next.statement_index
                    && borrow.borrowed_place().as_local() == Some(iterator.storage)).then_some(at)
            });
            let Some(receipt) = receipts.next().filter(|_| receipts.next().is_none()) else { continue };
            #[cfg(test)]
            { input_at = receipt; }
            let Some(cell) = state_at(&[receipt], false, false, None, None, Some(SegmentPoint::Before(receipt)))
                .synthetic.remove(&storage) else { continue };
            before = cell;
        }
        if before.holds.contains(&loan) && !after.holds.contains(&loan) {
            exhaustion_releases.entry(target).or_default().push(IteratorRelease {
                #[cfg(test)] storage, loan, edge: end.occurrence, #[cfg(test)] input_at, #[cfg(test)] before, #[cfg(test)] after,
            });
        }
    }

    let _ = (forward_edges, scoped_entries);
    RowsAndDead {
        out_rows,
        run_lines,
        dead_blocks,
        dead_lines,
        dead_regions,
        partly_dead,
        normal_end_dead,
        let_else_stores,
        dead_arms,
        effect_sites,
        exhaustion_releases,
    }
}

/// Stage 8c: analyzes every checked loop's entry, latch, break, and exit boundaries,
/// including iterator exhaustion releases and aliasing checks (`BodyFacts::loops`).
pub(super) fn analyze_loop_boundaries<'e, 'a, 'bwf, 'tcx>(
    eval: &mut StateEval<'e, 'a, 'bwf, 'tcx>,
    arms: &mut ArmsAndLegs<'tcx>,
    rows_dead: &mut RowsAndDead,
) -> rustc_data_structures::fx::FxIndexMap<rustc_hir::HirId, LoopState> {
    use rustc_hir::ExprKind;
    let env = eval.env;
    let tcx = env.tcx;
    let bwf = env.bwf;
    let body = env.body;
    let cx = env.cx;
    let rt_body = env.rt_body;
    let checked = env.checked;
    let executes = env.executes;
    let move_data = env.move_data;
    let rt_md = env.rt_md;
    let doms = body.basic_blocks.dominators();
    let columns = &eval.cols.columns;
    let synth = &eval.cols.synth;
    let iterators = &eval.holders_data.iterators;
    let item_moves = &eval.lookups.item_moves;
    let storage_entries = &eval.events_data.storage_entries;
    let legs = &mut arms.legs;
    let out_rows = &rows_dead.out_rows;
    let exhaustion_releases = &mut rows_dead.exhaustion_releases;
    let executes_at = |block| env.executes_at(block);
    let ldom = |a: Location, b: Location| env.ldom(a, b);
    let runtime_blocks = |bb: BasicBlock| env.runtime_blocks(bb);
    let runtime_locations = |loc: Location| env.runtime_locations(loc);
    let _ = (bwf, rt_body, move_data, rt_md, doms, iterators, item_moves, storage_entries, ldom, runtime_blocks);
    let mut loops = rustc_data_structures::fx::FxIndexMap::default();
    let boundaries = crate::facts::control::loop_boundaries(tcx, body, &checked);
    // #2020: a loan the `None` edge releases that a path through the loop
    // also ends inside it, on its way to a `break` (after the iterator's
    // last `next`): the iterator doesn't keep it until the loop ends on
    // that path, so the lender can be used there before the loop ends.
    // (Not an end on a path that leaves the function, a `return` or `?`:
    // that path's loan ends on the way out, lfD.)
    let reaches = |from: Location, to: Location| {
        if from.block == to.block && from.statement_index <= to.statement_index { return true; }
        let mut work: Vec<_> = real_successor_blocks(body, from.block).into_iter().collect();
        let mut seen = BTreeSet::new();
        while let Some(b) = work.pop() {
            if b == to.block { return true; }
            if seen.insert(b) { work.extend(real_successor_blocks(body, b)); }
        }
        false
    };
    let mut released_inside = rustc_data_structures::fx::FxIndexMap::<_, BTreeSet<usize>>::default();
    for (&target, releases) in exhaustion_releases.iter() {
        let breaks: Vec<Location> = boundaries.iter().filter(|b| b.id == target)
            .flat_map(|b| b.exits.iter().filter(|x| !x.exhaustion).map(|x| x.from)).collect();
        for release in releases {
            let Some(exit) = release.edge.successor else { continue };
            let inside = out_rows.iter().flat_map(|row| &row.facts).any(|end| matches!(end.fact, Fact::BorrowEnd { loan, .. } if loan == release.loan)
                && end.drop_route == DropRoute::Normal && end.occurrence != release.edge
                && doms.is_reachable(end.occurrence.at.block) && doms.is_reachable(exit.block) && !ldom(exit, end.occurrence.at)
                && breaks.iter().any(|&b| reaches(end.occurrence.at, b)));
            if inside { released_inside.entry(target).or_default().insert(release.loan); }
        }
    }
    let mut borrowed_slots = None;
    let mut may_alias = |place: Place<'tcx>, loc| {
        if place.is_indirect() { return true; }
        let borrowed = borrowed_slots.get_or_insert_with(|| {
            MaybeBorrowedLocals.iterate_to_fixpoint(tcx, body, None).into_results_cursor(body)
        });
        borrowed.seek_before_primary_effect(loc);
        borrowed.get().contains(place.local)
    };
    // An edge runs when the runtime CFG executes its source and takes it.
    // Both successors of a Boolean test remain in this graph.
    let running = |from: Location, to: Location| executes_at(from.block)
        && (from.successor_within_block() == to
            || runtime_blocks(from.block).any(|b| real_successor_blocks(&rt_body, b).into_iter().any(|t|
                executes.contains(&t) && t == to.block)));
    for bounds in boundaries {
        let crate::facts::control::LoopBoundary { id, head: at, entries, backedges, exits } = bounds;
        if !executes_at(at.block) { continue; }
        let route = legs.branch(id);
        route.loop_head = Some(at);
        let iteration = route.arms.entry(0).or_default();
        iteration.entries.extend(entries.iter().map(|&from| SegmentPoint::Edge { from, to: at.block.start_location() }));
        iteration.exits.extend(backedges.iter().map(|&from| SegmentPoint::Edge { from, to: at.block.start_location() }));
        for exit in &exits {
            route.arms.entry(usize::from(exit.exhaustion)).or_default().exits.push(SegmentPoint::Edge {
                from: exit.last, to: exit.continuation,
            });
        }
        route.join = exits.first().map(|exit| exit.continuation)
            .filter(|&join| exits.iter().all(|exit| exit.continuation == join));
        let mut edge = |from, to, kind, jump| {
            let runs = running(from, to);
            let state = eval.state_at(&[from], true, !runs, (!runs).then_some(&[]), None, None);
            LoopEdge { from, to, landing_row: None, kind, runs, jump, state, shared_storage_ends: None }
        };
        let head_entry = at.block.start_location();
        let mut edges = Vec::new();
        edges.extend(entries.iter().map(|&from| edge(from, head_entry, LoopEdgeKind::Entry, None)));
        edges.extend(backedges.iter().map(|&from| edge(from, head_entry, LoopEdgeKind::Backedge, None)));
        edges.extend(exits.iter().map(|exit| {
            let kind = if exit.exhaustion { LoopEdgeKind::Exhaustion } else { LoopEdgeKind::Break };
            let mut edge = edge(exit.from, exit.to, kind, Some(exit.jump));
            if kind == LoopEdgeKind::Break {
                edge.shared_storage_ends.clone_from(&exit.shared_storage_ends);
                edge.landing_row = cx.rows.row.get(&exit.continuation).copied();
            }
            edge
        }));
        edges.dedup_by_key(|e| (e.from, e.to, e.jump));
        let head = eval.state_at(&[at], false, false, None, None, None);
        let entry = if at.statement_index > 0 || at == Location::START {
            // SimplifyCfg can absorb pre-loop effects into the head block.
            // The head is the FalseUnwind, after these effects.
            head.clone()
        } else {
            eval.state_at(&entries, true, false, None, None, None)
        };
        let executable_backedges: Vec<_> = edges.iter().filter(|e| e.runs && e.kind == LoopEdgeKind::Backedge)
            .map(|e| e.from).collect();
        let next_iteration = (!executable_backedges.is_empty())
            .then(|| eval.state_at(&executable_backedges, true, false, None, None, None));
        // The first pass is certain when no running path from the loop's
        // entry takes an exhaustion exit (a `for` loop's `None`, a `while`
        // condition's `false`) before a back edge brings it round again.
        let always_enters = {
            // (An exit inside a block, not on its terminator's edge, is
            // taken whenever its block runs: blocks run straight through.)
            let inside = |from: Location, b| b == from.block && from != body.terminator_loc(from.block);
            let edge_is = |from: Location, to: Location, b, t| b == from.block
                && from == body.terminator_loc(from.block) && t == to.block;
            let backedge_blocks: BTreeSet<_> = backedges.iter().map(|l| l.block).collect();
            let mut work: Vec<_> = entries.iter().flat_map(|from| runtime_blocks(from.block))
                .flat_map(|b| real_successor_blocks(&rt_body, b))
                .filter(|t| executes.contains(t) && *t == at.block).collect();
            // (No entry edge into the head: the head is the body's first
            // block, or the entry's effects were absorbed into it. Start at
            // the head.)
            if work.is_empty() && executes.contains(&at.block) {
                work.push(at.block);
            }
            let mut seen = BTreeSet::new();
            let mut skips = false;
            while let Some(b) = work.pop() {
                if skips || !seen.insert(b) { continue; }
                if exits.iter().any(|e| e.exhaustion && inside(e.from, b)) { skips = true; }
                if exits.iter().any(|e| inside(e.from, b)) { continue; }
                for t in real_successor_blocks(&rt_body, b) {
                    if !executes.contains(&t) { continue; }
                    if exits.iter().any(|e| e.exhaustion && edge_is(e.from, e.to, b, t)) { skips = true; }
                    let leaves = exits.iter().any(|e| edge_is(e.from, e.to, b, t));
                    let round_again = t == at.block && backedge_blocks.contains(&b);
                    if !leaves && !round_again { work.push(t); }
                }
            }
            !skips
        };
        let runtime_exits: Vec<_> = exits.iter().filter(|e| running(e.from, e.to)).map(|e| e.from).collect();
        let continuation = (!runtime_exits.is_empty()).then(|| {
            let first = &exits[0];
            let adjacent: BTreeMap<_, _> = exits.iter().map(|e| (e.last, e.continuation)).collect();
            let exact = exits.iter().all(|exit| exit.continuation == first.continuation)
                && (first.continuation.statement_index > 0
                    || crate::facts::graph::incoming(body, first.continuation.block).iter()
                        .all(|bb| adjacent.contains_key(&body.terminator_loc(*bb))));
            if exact {
                eval.state_at(&[first.continuation], false, false, None, None, None)
            } else {
                // The shared continuation can also be reached from
                // outside the loop. Read only the edges after their cleanup.
                let last: Vec<_> = adjacent.keys().copied().collect();
                let runtime_last: Vec<_> = exits.iter().filter(|e| running(e.from, e.to))
                    .map(|e| e.last).collect::<BTreeSet<_>>().into_iter().flat_map(runtime_locations).collect();
                eval.state_at(&last, true, false, Some(&runtime_last), Some(&adjacent), None)
            }
        });

        // Follow the edges backwards within an iteration. A write is
        // guaranteed before an exit only when no path from the head to
        // that exit bypasses it. Earlier iterations may still change the
        // state reported at the head and on every exit.
        let mut region = BTreeMap::new();
        let mut work = runtime_exits.clone();
        work.extend(&executable_backedges);
        while let Some(loc) = work.pop() {
            if region.contains_key(&loc) { continue; }
            let previous = if loc == at {
                Vec::new()
            } else if loc.statement_index > 0 {
                vec![Location { statement_index: loc.statement_index - 1, ..loc }]
            } else {
                // A runtime copy of a block stands for its original.
                crate::facts::rows::real_predecessors(&rt_body, loc.block).into_iter()
                    .collect::<BTreeSet<_>>().into_iter()
                    .filter(|&p| body.basic_blocks.dominators().dominates(at.block, p))
                    .map(|p| body.terminator_loc(p)).filter(|&from| running(from, loc)).collect()
            };
            work.extend(&previous);
            region.insert(loc, previous);
        }
        // The ends of a drawn pass: the back edges from the end of the body,
        // or (none runs) the running `break`s. A `continue`'s back edge
        // leaves the drop tree MIR building makes for the jumps, whose
        // `goto` has no span.
        let mut pass_ends: Vec<_> = executable_backedges.iter().copied()
            .filter(|loc| !body.source_info(*loc).span.is_dummy()).collect();
        if pass_ends.is_empty() {
            pass_ends.extend(edges.iter().filter(|e| e.runs && e.kind == LoopEdgeKind::Break).map(|e| e.from));
        }
        let mut round_region = BTreeSet::new();
        let mut work = executable_backedges;
        while let Some(loc) = work.pop() {
            if round_region.insert(loc) {
                work.extend(region.get(&loc).into_iter().flatten());
            }
        }
        let loop_span = tcx.hir_span(id);
        let inside = |loc: Location| executes_at(loc.block) && !body[loc.block].is_cleanup
            && body.basic_blocks.dominators().dominates(at.block, loc.block)
            && loop_span.contains(body.source_info(loc).span);
        let is_operand = |loc: Location| match body[loc.block].statements.get(loc.statement_index) {
            Some(s) => !matches!(s.kind, StatementKind::StorageLive(_) | StatementKind::StorageDead(_)),
            None => !matches!(body[loc.block].terminator().kind, TerminatorKind::Drop { .. }),
        };
        let outside_region: Vec<_> = cx.rows.row.keys().copied()
            .filter(|loc| !region.contains_key(loc) && inside(*loc)).collect();
        let mut result_moves = BTreeMap::<_, Vec<_>>::new();
        for exit in exits.iter().filter(|e| !e.exhaustion && running(e.from, e.to)) {
            let Some(result) = exit.result else { continue; };
            let rustc_hir::Node::Expr(expr) = tcx.hir_node(exit.jump) else { continue; };
            let ExprKind::Break(_, Some(value)) = expr.kind else { continue; };
            result_moves.entry((exit.jump.local_id, exit.from, exit.to)).or_default()
                .extend(break_result_moves(body, result, value.span, &region, &mut may_alias));
        }
        let mut changes = BTreeMap::<_, LoopChange>::new();
        for (_, place, name) in columns.iter().chain(synth) {
            if head.locals.get(name) != Some(&Some(place.local)) { continue; }
            let affects = |path: MovePathIndex| place_under(*place, move_data.move_paths[path].place);
            let mut writes = BTreeSet::new();
            let mut moves = BTreeSet::new();
            let mut moved_part = false;
            for &loc in region.keys() {
                if move_data.init_loc_map[loc].iter().any(|i| affects(move_data.inits[*i].path)) {
                    writes.insert(loc);
                }
                if is_operand(loc) {
                    for &m in move_data.loc_map[loc].iter() {
                        let path = move_data.moves[m].path;
                        if affects(path) {
                            moves.insert(loc);
                        } else if place_under(move_data.move_paths[path].place, *place) {
                            moved_part = true;
                        }
                    }
                }
            }
            let moved_away = outside_region.iter().any(|&loc| is_operand(loc)
                && move_data.loc_map[loc].iter().any(|m| affects(move_data.moves[*m].path)));
            let wrote_away = outside_region.iter().any(|&loc|
                move_data.init_loc_map[loc].iter().any(|i| affects(move_data.inits[*i].path)));
            if moves.is_empty() && !moved_part && writes.is_empty() && !moved_away && !wrote_away { continue; }
            let mut work = runtime_exits.clone();
            let mut seen = BTreeSet::new();
            let mut writes_on_all_exits = !work.is_empty();
            while let Some(loc) = work.pop() {
                if writes.contains(&loc) || !seen.insert(loc) { continue; }
                if region[&loc].is_empty() {
                    writes_on_all_exits = false;
                    break;
                }
                work.extend(&region[&loc]);
            }
            // A pass keeps the value where some path back from one of its
            // ends reaches the head without a move. (`all = all + &name`
            // fills it again on the move's own row: nothing is missing.)
            let refilled = |from: Location| writes.iter().any(|&to| cx.rows.row.get(&to) == cx.rows.row.get(&from)
                && from.dominates(to, body.basic_blocks.dominators()));
            let gone: BTreeSet<_> = moves.iter().copied().filter(|&loc| !refilled(loc)).collect();
            let mut work = pass_ends.clone();
            let mut seen = BTreeSet::new();
            let mut given_up = !gone.is_empty();
            while let Some(loc) = work.pop() {
                if !given_up { break; }
                if gone.contains(&loc) || !seen.insert(loc) { continue; }
                let Some(previous) = region.get(&loc) else { continue };
                given_up = !previous.is_empty();
                work.extend(previous);
            }
            let mut change = LoopChange {
                given_up,
                moved: !moves.is_empty(), moved_away, wrote: !writes.is_empty(), wrote_away, writes_on_all_exits,
                ..Default::default()
            };
            for edge in edges.iter().filter(|e| e.runs && e.jump.is_some()) {
                let Some(jump) = edge.jump else { continue; };
                let carrying = result_moves.get(&(jump.local_id, edge.from, edge.to)).is_some_and(|operands|
                    operands.iter().any(|&(loc, moved)| moves.contains(&loc) && place_under(*place, moved)));
                change.carried |= carrying;
                if !matches!(edge.state.state.get(name), Some(&Init::Moved | &Init::Maybe)) { continue; }
                match edge.kind {
                    LoopEdgeKind::Break if !carrying => {
                        change.moved_at_break = true;
                        let mut arms = crate::facts::control::enclosing_arms(tcx, jump, false);
                        arms.retain(|arm| match tcx.hir_node(arm.branch) {
                            rustc_hir::Node::Expr(e) => match e.kind {
                                rustc_hir::ExprKind::If(..) => !tcx.hir_parent_iter(arm.branch).take(2)
                                    .any(|(_, node)| matches!(node, rustc_hir::Node::Expr(parent)
                                        if matches!(parent.kind, rustc_hir::ExprKind::Loop(_, _, rustc_hir::LoopSource::While, _)))),
                                rustc_hir::ExprKind::Match(_, _, source) => matches!(source, rustc_hir::MatchSource::Normal),
                                _ => true,
                            },
                            _ => true,
                        });
                        change.branch_move |= !arms.is_empty() && moves.iter().any(|&loc| {
                            crate::facts::control::enclosing_arms(tcx, body.location_to_hir_id(loc), false)
                                .iter().any(|arm| arms.contains(arm))
                        });
                    }
                    LoopEdgeKind::Exhaustion => change.moved_at_exhaustion = true,
                    _ => {}
                }
            }
            changes.insert(name.clone(), change);
        }
        loops.insert(id, LoopState {
            at, row: cx.r.line_lo(tcx.hir_span(id)), entry, head, next_iteration, continuation, edges,
            exhaustion_releases: exhaustion_releases.shift_remove(&id).unwrap_or_default(),
            released_inside: released_inside.shift_remove(&id).unwrap_or_default(),
            always_enters, changes,
        });
    }

    let _ = (reaches, legs);
    loops
}

/// Stage 8d1: collects a single conditional join's predecessors, incoming executable edges,
/// merged continuation state, backward region slice, entry state, and staged result stores.
#[allow(clippy::too_many_arguments)]
fn collect_conditional_join_region<'e, 'a, 'bwf, 'tcx>(
    eval: &mut StateEval<'e, 'a, 'bwf, 'tcx>,
    arms: &mut ArmsAndLegs<'tcx>,
    #[cfg_attr(not(test), allow(unused_variables))]
    out_rows: &mut [Row],
    boundaries: &[(rustc_hir::HirId, Location)],
    completed: &[(rustc_hir::HirId, Location, BTreeSet<BasicBlock>)],
    id: rustc_hir::HirId,
    at: Location,
) -> Option<JoinRegion<'tcx>> {
    use rustc_hir::ExprKind;
    let env = eval.env;
    let flags = eval.flags;
    let cols = eval.cols;
    let tcx = env.tcx;
    let body = env.body;
    let rt_body = env.rt_body;
    let cx = env.cx;
    let switches = env.switches;
    let runs = env.runs;
    let checked = env.checked;
    let executes = env.executes;
    let move_data = env.move_data;
    let doms = body.basic_blocks.dominators();
    #[cfg(test)]
    let branch_spans = &arms.branch_spans;
    #[cfg(test)]
    let exec_order = &eval.loans_data.exec_order;
    let drop_holders_at_reassign = &eval.lookups.drop_holders_at_reassign;
    let fieldless_arms = &arms.fieldless_arms;
    let guard_edges = &arms.guard_edges;
    let arm_boundaries = &mut arms.arm_boundaries;
    let legs = &mut arms.legs;
    let runtime_rows = env.runtime_rows();
    let runtime_locations = |loc: Location| env.runtime_locations(loc);
    let original_location = |loc: Location| env.original_location(loc);
    let arm_paths = |locations: &[Location]| arm_paths_for(env, flags, cols, guard_edges, locations);
    let mut state_at = |exits: &[Location], after: bool, imaginary: bool, runtime: Option<&[Location]>,
                        adjacent: Option<&BTreeMap<Location, Location>>, point: Option<SegmentPoint>| -> State {
        eval.state_at(exits, after, imaginary, runtime, adjacent, point)
    };
    let _ = (rt_body, switches, doms, drop_holders_at_reassign, fieldless_arms, arm_paths);
    if !checked.contains(&at.block) { return None; }
    let span = tcx.hir_span(id);
    let mut preds: Vec<_> = if at.statement_index == 0 {
        crate::facts::graph::incoming(body, at.block).iter()
            .filter(|p| checked.contains(p)).map(|p| body.terminator_loc(*p)).collect()
    } else {
        vec![Location { statement_index: at.statement_index - 1, ..at }]
    };
    // SimplifyCfg can fold nested joins into the same block. Rustc's
    // completion jumps retain the enclosing expression's SourceInfo.
    // An edge completing only an enclosing expression skips this join.
    if let Some((_, _, ran)) = completed.iter().find(|(other, ..)| *other == id) {
        preds.retain(|from| ran.contains(&from.block) || switches.iter()
            .any(|exit| exit.branch == Some(id) && exit.edge.switch.block == from.block));
    }
    let block_pred_count = preds.len();
    preds.retain(|&from| {
        let source = body.source_info(from).span;
        !boundaries.iter().any(|&(other, dest)| dest == at && other != id
            && source == tcx.hir_span(other) && source != span && source.contains(span))
    });
    let edge_runs = |from: Location| runs.contains(&from.block)
        && (at.statement_index != 0 || real_successor_blocks(body, from.block).contains(&at.block));
    let incoming: Vec<_> = preds.iter().copied().filter(|&from| edge_runs(from)).collect();
    // Runtime dataflow reads every executable copy of an edge's source;
    // a borrowck-only edge need not have a normal successor.
    let executes = &executes;
    let runtime_rows = &runtime_rows;
    let runtime_edge = |from: Location| runtime_locations(from).filter(move |&copy|
        runtime_rows.real_succs(copy).into_iter().any(|to| executes.contains(&to.block)
            && original_location(to) == at));
    let runtime_incoming: Vec<_> = incoming.iter().copied().flat_map(runtime_edge).collect();
    let checked_only = runtime_incoming.is_empty();
    if preds.is_empty() { return None; }
    legs.branch(id).join = Some(at);
    #[cfg(test)]
    let completed_local = body.basic_blocks[at.block].statements.get(at.statement_index).and_then(|first| {
        let StatementKind::FakeRead(read) = &first.kind else { return None };
        let (rustc_middle::mir::FakeReadCause::ForLet(_), place) = &**read else { return None };
        place.as_local()
    });
    #[cfg(test)]
    if let Some(local) = completed_local.filter(|_| branch_spans.labeled.contains(&span)) {
        let line = tcx.end_row_of(span).0;
        // Follow the completed initializer to the end of its row.
        // More MIR on that row can move or borrow the new binding.
        let mut work = vec![at];
        let mut seen = BTreeSet::new();
        let mut exits = Vec::new();
        while let Some(loc) = work.pop() {
            if !seen.insert(loc) { continue; }
            for next in cx.r.real_succs(loc) {
                if (cx.row_of(next) != line && exec_order.strictly_acyclic_reaches(loc, next))
                    || (next.block != loc.block && !exec_order.block_dominates(at.block, next.block)) {
                    exits.push(next);
                } else {
                    work.push(next);
                }
            }
        }
        let mut completed = state_at(&exits, false, false, None, None, None);
        completed.state.retain(|name, _| completed.locals.get(name) == Some(&Some(local)));
        if let Some(row) = out_rows.iter_mut().find(|r| r.line == line).filter(|_| !completed.state.is_empty()) {
            row.completed_bindings.push(completed);
        }
    }
    // The arms' join connectors precede the merged state. A loan's
    // holder can still be initialized on one incoming edge only.
    let mut by_arm = BTreeMap::<_, (Vec<_>, Vec<_>)>::new();
    let mut input_arms = BTreeMap::new();
    for &pred in &preds {
        let mut copies = runtime_edge(pred).peekable();
        let runs = copies.peek().is_some();
        let arm = if runs {
            let mut arms = copies.map(|copy| crate::facts::control::join_input_arm(
                tcx, body, &rt_body, &executes, &switches, original_location, id, at, copy,
            ));
            arms.next().flatten().filter(|&index| arms.all(|other| other == Some(index)))
        } else {
            let direct = (at.statement_index == 0).then(|| SwitchEdge { switch: pred, successor: at.block })
                .and_then(|edge| crate::facts::control::entered(&switches, edge)).filter(|arm| arm.branch == id);
            // A checked-only arm may lack a runtime path or a
            // body scope, as with an impossible implicit else.
            let mut arms: BTreeSet<_> = switches.iter().filter(|exit| exit.branch == Some(id)
                && doms.dominates(exit.edge.successor, pred.block))
                .filter_map(|exit| exit.arm).collect();
            direct.map(|arm| arm.index).or_else(|| arms.pop_first().filter(|_| arms.is_empty())).or_else(|| {
                arm_paths(&[pred]).pop()?.into_iter().find(|arm| arm.branch == id).map(|arm| arm.index)
            })
        };
        if let Some(arm) = arm {
            let (real, checked) = by_arm.entry(arm).or_default();
            if runs {
                input_arms.insert(pred, arm);
                real.push(pred);
            } else {
                checked.push(pred);
            }
        }
    }
    for (arm, (real, checked)) in by_arm {
        let bounds = arm_boundaries.entry(id).or_default().entry(arm).or_default();
        bounds.join_runs = !real.is_empty();
        let entries = if bounds.join_runs { real } else { checked };
        legs.branch(id).arms.entry(arm).or_default().exits.extend(entries.iter().map(|&from| {
            SegmentPoint::Edge { from, to: at }
        }));
        let point = SegmentPoint::Edge { from: entries[0], to: at };
        bounds.join_from_row = bounds.join_runs.then(|| {
            let row = *cx.rows.row.get(&entries[0])?;
            entries.iter().all(|entry| cx.rows.row.get(entry) == Some(&row)).then_some(row)
        }).flatten();
        bounds.join = Some(state_at(&entries, true, false, None, None, Some(point)));
        bounds.join_references_only = drop_holders_at_reassign.is_empty()
            && !fieldless_arms.contains(&crate::facts::SourceArm { branch: id, index: arm });
    }
    let unshared = preds.len() == block_pred_count;
    let state = if unshared {
        state_at(&[at], false, false, checked_only.then_some(&[][..]), None, None)
    } else {
        state_at(&preds, true, false, Some(&runtime_incoming), None, None)
    };

    let tests: Vec<_> = match tcx.hir_node(id) {
        rustc_hir::Node::Expr(e) => match e.kind {
            ExprKind::If(cond, ..) => vec![cond.span],
            ExprKind::Match(scrutinee, arms, _) => std::iter::once(scrutinee.span)
                .chain(arms.iter().filter_map(|arm| arm.guard.map(|g| g.span))).collect(),
            _ => vec![],
        },
        _ => vec![],
    };
    let inside = |loc| span.contains(body.source_info(loc).span.source_callsite());
    // Rustc can insert an unspanned jump between a failed let-chain
    // test and the else arm. Keep that edge in the backward slice.
    let in_region = |loc: Location| inside(loc) || loc == body.terminator_loc(loc.block)
        && body.source_info(loc).span.is_dummy() && matches!(body[loc.block].terminator().kind, TerminatorKind::Goto { .. });
    let mut region = BTreeMap::<Location, Vec<Location>>::new();
    let mut work = incoming.clone();
    while let Some(loc) = work.pop() {
        if region.contains_key(&loc) { continue; }
        let previous = if !in_region(loc) {
            vec![]
        } else if loc.statement_index > 0 {
            vec![Location { statement_index: loc.statement_index - 1, ..loc }]
        } else {
            crate::facts::graph::incoming(rt_body, loc.block).iter().copied()
                .filter(|p| runs.contains(p))
                .map(|p| body.terminator_loc(p)).collect()
        };
        work.extend(&previous);
        region.insert(loc, previous);
    }
    let entries: Vec<_> = region.iter().filter(|(loc, previous)| {
        in_region(**loc) && (previous.is_empty() || previous.iter().any(|&prev| !in_region(prev)))
    }).map(|(&loc, _)| loc).collect();
    let entry = state_at(&entries, false, false, None, None, None);
    let effect_on_every_path = |effects: &BTreeSet<Location>| {
        if effects.is_empty() { return false; }
        let mut work = incoming.clone();
        let mut seen = BTreeSet::new();
        while let Some(l) = work.pop() {
            if effects.contains(&l) || !seen.insert(l) { continue; }
            let previous = &region[&l];
            if previous.is_empty() { return false; }
            work.extend(previous);
        }
        true
    };
    let writes_to = |place: Place<'tcx>| -> BTreeSet<_> {
        region.keys().copied().filter(|&l| inside(l) && move_data.init_loc_map[l].iter().any(|i| {
            let dest = move_data.move_paths[move_data.inits[*i].path].place;
            dest.local == place.local && place.projection.starts_with(dest.projection)
        })).collect()
    };
    let staged = conditional_result_stores(tcx, body, at, |place| cx.names.root(place).is_some(),
        |place| effect_on_every_path(&writes_to(place)));

    Some(JoinRegion {
        id,
        at,
        span,
        preds,
        incoming,
        input_arms,
        checked_only,
        unshared,
        state,
        tests,
        region,
        entry,
        staged,
    })
}

/// Stage 8d2: computes per-edge snapshots, diverging-arm moves, and per-column change/assignment
/// classifications for a single conditional join (`JoinRegion`) and inserts the `Join`.
fn analyze_conditional_join_changes<'e, 'a, 'bwf, 'tcx>(
    eval: &mut StateEval<'e, 'a, 'bwf, 'tcx>,
    arms: &ArmsAndLegs<'tcx>,
    jr: JoinRegion<'tcx>,
    joins: &mut rustc_data_structures::fx::FxIndexMap<rustc_hir::HirId, Join>,
) {
    use rustc_hir::ExprKind;
    let env = eval.env;
    let tcx = env.tcx;
    let body = env.body;
    let typing_env = env.typing_env;
    let cx = env.cx;
    let runs = env.runs;
    let executes = env.executes;
    let columns = &eval.cols.columns;
    let synth = &eval.cols.synth;
    let move_data = env.move_data;
    let base = eval.pol_data.base;
    let synthetic_places = &eval.events_data.synthetic_places;
    let arm_boundaries = &arms.arm_boundaries;
    let runtime_rows = env.runtime_rows();
    let executes_at = |block| env.executes_at(block);
    let runtime_locations = |loc: Location| env.runtime_locations(loc);
    let original_location = |loc: Location| env.original_location(loc);
    let JoinRegion {
        id,
        at,
        span,
        preds,
        incoming,
        input_arms,
        checked_only,
        unshared,
        mut state,
        tests,
        region,
        entry,
        staged,
    } = jr;
    let edge_runs = |from: Location| runs.contains(&from.block)
        && crate::facts::rows::real_successor_blocks(body, from.block).contains(&at.block);
    let runtime_rows = &runtime_rows;
    let runtime_edge = |from: Location| runtime_locations(from).filter(move |&copy|
        runtime_rows.real_succs(copy).into_iter().any(|s| executes.contains(&s.block) && original_location(s) == at));
    let edge_executes = |from| runtime_edge(from).next().is_some();
    let in_test = |loc| tests.iter().any(|span| span.contains(body.source_info(loc).span.source_callsite()));
    let inside = |loc| span.contains(body.source_info(loc).span.source_callsite());
    let effect_on_every_path = |effects: &BTreeSet<Location>| {
        if effects.is_empty() { return false; }
        let mut work = incoming.clone();
        let mut seen = BTreeSet::new();
        while let Some(l) = work.pop() {
            if effects.contains(&l) || !seen.insert(l) { continue; }
            let previous = &region[&l];
            if previous.is_empty() { return false; }
            work.extend(previous);
        }
        true
    };
    let writes_to = |place: Place<'tcx>| -> BTreeSet<_> {
        region.keys().copied().filter(|&l| inside(l) && move_data.init_loc_map[l].iter().any(|i| {
            let dest = move_data.move_paths[move_data.inits[*i].path].place;
            dest.local == place.local && place.projection.starts_with(dest.projection)
        })).collect()
    };
    let mut state_at = |exits: &[Location], after: bool, imaginary: bool, runtime: Option<&[Location]>,
                        adjacent: Option<&BTreeMap<Location, Location>>, point: Option<SegmentPoint>| -> State {
        eval.state_at(exits, after, imaginary, runtime, adjacent, point)
    };
    let _ = (typing_env, base, synthetic_places, arm_boundaries, executes_at, &input_arms);
    let mut changes = BTreeMap::new();
    let mut assignments = BTreeMap::new();
    let mut unchanged_shared_refs = BTreeMap::new();
    let if_edges = preds.len() >= 2 && preds.iter().all(|p| body.source_info(*p).span == span);
    let edge_states: Vec<_> = preds.iter().map(|&from| {
        let executable = edge_executes(from);
        let runtime: Vec<Location> = runtime_edge(from).collect();
        // A sole checked predecessor includes its normal return effect
        // at the destination (a Call initializes its result there).
        #[cfg(test)]
        let (mut edge_state, synthetic) = if unshared && preds.len() == 1 {
            (state.state.clone(), state.synthetic.clone())
        } else {
            let edge = state_at(&[from], true, !edge_runs(from), Some(&runtime), None,
                (!synthetic_places.is_empty()).then_some(SegmentPoint::Edge { from, to: at }));
            (edge.state, edge.synthetic)
        };
        #[cfg(not(test))]
        let mut edge_state = if unshared && preds.len() == 1 {
            state.state.clone()
        } else {
            state_at(&[from], true, !edge_runs(from), Some(&runtime), None,
                (!synthetic_places.is_empty()).then_some(SegmentPoint::Edge { from, to: at })).state
        };
        match body[from.block].terminator().kind {
            TerminatorKind::Call { destination, target: Some(target), .. }
                if from == body.terminator_loc(from.block) && at == target.start_location() =>
            {
                for (_, place, name) in columns.iter().chain(synth) {
                    if place.local == destination.local && place.projection.starts_with(destination.projection) {
                        edge_state.insert(name.clone(), Init::Own);
                    }
                }
            }
            _ => {}
        }
        JoinEdge {
            from, runs: executable, arm: input_arms.get(&from).copied(), state: edge_state,
            #[cfg(test)]
            synthetic,
        }
    }).collect();
    // The continuation's predecessors cannot tell us what happened
    // on a returning arm. Associate moves through rustc's source scope,
    // then prove with the normal MIR CFG that their path cannot reach
    // this join. No source-row or variable-name matching decides it.
    let mut diverging = Vec::new();
    for (bb, data) in body.basic_blocks.iter_enumerated() {
        if data.is_cleanup || !executes_at(bb) { continue; }
        for statement_index in 0..=data.statements.len() {
            let loc = Location { block: bb, statement_index };
            if region.contains_key(&loc) || (move_data.loc_map[loc].is_empty() && statement_index != data.statements.len())
                || data.statements.get(statement_index).is_some_and(|s|
                    matches!(s.kind, StatementKind::StorageLive(_) | StatementKind::StorageDead(_)))
                || !crate::facts::control::enclosing_arms(tcx, body.location_to_hir_id(loc), false)
                    .iter().any(|arm| arm.branch == id) { continue; }
            let moved: BTreeSet<_> = columns.iter().chain(synth).filter(|(_, place, name)| {
                state.locals.get(name) == Some(&Some(place.local)) && move_data.loc_map[loc].iter().any(|m| {
                    let source = move_data.move_paths[move_data.moves[*m].path].place;
                    source.local == place.local && place.projection.starts_with(source.projection)
                })
            }).map(|(_, _, name)| name.clone()).collect();
            let mut work = vec![loc];
            let mut seen = BTreeSet::new();
            let mut reaches = false;
            let mut returns = false;
            let mut other_end = false;
            while let Some(next) = work.pop() {
                if next == at { reaches = true; break; }
                if !seen.insert(next) { continue; }
                // Reaching the function's Return after breaking out
                // of a loop does not make this a returning branch.
                // The compiler source scope identifies that transfer;
                // it only weakens the label, never decides reachability.
                let hir = body.location_to_hir_id(next);
                other_end |= std::iter::once((hir, tcx.hir_node(hir))).chain(tcx.hir_parent_iter(hir))
                    .take_while(|(parent, _)| *parent != id)
                    .any(|(_, node)| matches!(node, rustc_hir::Node::Expr(e)
                        if matches!(e.kind, ExprKind::Break(..) | ExprKind::Continue(_))));
                let successors = cx.r.real_succs(next);
                if successors.is_empty() {
                    if matches!(body[next.block].terminator().kind, TerminatorKind::Return) {
                        returns = true;
                    } else { other_end = true; }
                }
                // A backedge is not evidence that the arm returns.
                other_end |= successors.iter().any(|to| body.basic_blocks.dominators().dominates(to.block, next.block)
                    && (to.block != next.block || to.statement_index <= next.statement_index));
                work.extend(successors);
            }
            if !reaches { diverging.push(JoinDiverging { from: loc, moved, returns: returns && !other_end }); }
        }
    }
    for (_, place, name) in columns.iter().chain(synth) {
        if state.locals.get(name) != Some(&Some(place.local)) { continue; }
        let affects = |path: MovePathIndex| {
            let operand = move_data.move_paths[path].place;
            operand.local == place.local && place.projection.starts_with(operand.projection)
        };
        let writes = writes_to(*place);
        let mut moves = BTreeSet::new();
        for &l in region.keys().filter(|&&l| inside(l)) {
            if !body[l.block].statements.get(l.statement_index)
                .is_some_and(|s| matches!(s.kind, StatementKind::StorageDead(_) | StatementKind::StorageLive(_)))
                && move_data.loc_map[l].iter().any(|m| affects(move_data.moves[*m].path))
            {
                moves.insert(l);
            }
        }
        let moved = !moves.is_empty();
        let wrote = !writes.is_empty();
        // If the conditional rejoins on a back edge, this set of
        // predecessors describes only the continuing iterations. A
        // first-pass exit need never see an assignment on that edge.
        let returns_to_header = matches!(body[at.block].terminator().kind,
            TerminatorKind::Goto { target } if body.basic_blocks.dominators().is_reachable(at.block)
                && body.basic_blocks.dominators().dominates(target, at.block));
        let writes_on_all_paths = effect_on_every_path(&writes) && !returns_to_header;
        let result_store = staged.iter().find_map(|&(dest, at)| place_under(*place, dest).then_some(at));
        let staged_result = result_store.is_some();
        let writes_away = !wrote && state.state.get(name) == Some(&Init::Maybe) && cx.rows.row.keys().any(|&l|
            inside(l) && runs.contains(&l.block) && !body[l.block].is_cleanup && !region.contains_key(&l)
                && move_data.init_loc_map[l].iter().any(|i| affects(move_data.inits[*i].path)));
        let before = entry.state.get(name).filter(|_| entry.locals.get(name) == Some(&Some(place.local)));
        // An initialized immutable binding cannot be assigned again,
        // including on an exiting arm. Ending its loan leaves the
        // shared reference value in the slot.
        if let Some(local) = place.as_local().filter(|_| !moved && !wrote && !staged_result
            && before == Some(&Init::Own) && state.state.get(name) == Some(&Init::Own)) {
            let decl = &body.local_decls[local];
            if !decl.mutability.is_mut() && decl.ty.ref_mutability().is_some_and(|m| !m.is_mut()) {
                // Only borrowck-tracked loans add an end explanation
                // to a join that already describes the binding's moves.
                let lost_loan = entry.holds.get(name).is_some_and(|before| before.iter().any(|id|
                    *id < base && state.holds.get(name).is_none_or(|after| !after.contains(id))));
                unchanged_shared_refs.insert(local, if lost_loan {
                    SharedReferenceJoin::LoanEnded
                } else {
                    SharedReferenceJoin::Unchanged
                });
            }
        }
        if moved || wrote || staged_result || writes_away {
            let entry_maybe = matches!(before, Some(&Init::Maybe | &Init::Moved));
            let replaces_moved = moved && wrote && {
                let mut work: Vec<_> = writes.iter().flat_map(|l| region[l].iter().copied()).collect();
                let mut seen = BTreeSet::new();
                let mut replaced = false;
                while let Some(l) = work.pop() {
                    if !seen.insert(l) { continue; }
                    if moves.contains(&l) {
                        replaced = true;
                        break;
                    }
                    work.extend(&region[&l]);
                }
                replaced
            };
            let test_moves: BTreeSet<_> = moves.iter().copied().filter(|&at| in_test(at)).collect();
            let test_writes = writes.iter().copied().filter(|&at| in_test(at)).collect::<BTreeSet<_>>();
            changes.insert(name.clone(), JoinChange {
                moved, wrote, writes_on_all_paths, entry_maybe, replaces_moved, staged_result, result_store,
                moves_on_all_paths: effect_on_every_path(&moves),
                test_moved: !test_moves.is_empty(),
                test_wrote: !test_writes.is_empty(),
                test_writes_on_all_paths: writes_on_all_paths && effect_on_every_path(&test_writes),
                writes_away,
                entry_own: before == Some(&Init::Own),
                entry_some_paths: before == Some(&Init::Maybe),
            });
        }
        if let Some(mixed) = state.mixed_init.get_mut(name) {
            mixed.assigned_in_some_arms = wrote && !writes_on_all_paths;
        }
        // Runtime says the value is gone, though borrowck keeps it
        // as a maybe: the write the checker considers may not run.
        let skipped = state.borrowck_maybe.contains(name);
        if skipped || state.state.get(name) == Some(&Init::Maybe) {
            if moved && state.cause.get(name) == Some(&EmptyCause::Moved) {
                state.moved_in_arm.insert(name.clone());
            }
            if if_edges && place.projection.is_empty() && wrote {
                let always = state.always_assigned.contains(name);
                let runtime_own = |runs: bool| edge_states.iter().filter(|edge|
                    edge.runs == runs && edge.state.get(name) == Some(&Init::Own)).map(|edge| edge.from).collect::<Vec<_>>();
                let own = runtime_own(true);
                let runtime_empty = edge_states.iter().any(|edge| edge.runs
                    && matches!(edge.state.get(name), Some(&Init::Moved | &Init::Unassigned)));
                let (word, mut work) = if own.is_empty() {
                    (skipped.then_some(JoinAssignment::Skipped), runtime_own(false))
                } else {
                    ((always || runtime_empty).then_some(if always { JoinAssignment::Always } else { JoinAssignment::Sometimes }), own)
                };
                if let Some(word) = word {
                    let mut seen = BTreeSet::new();
                    while let Some(l) = work.pop() {
                        if !seen.insert(l) { continue; }
                        if writes.contains(&l) {
                            assignments.insert(name.clone(), word);
                            break;
                        }
                        work.extend(&region[&l]);
                    }
                }
            }
        }
    }
    let source = body.source_info(at).span.source_callsite();
    let continuation_row = span.contains(source).then(|| {
        tcx.row_of(source).0
    });
    joins.insert(id, Join { at, continuation_row, state, incoming: edge_states, diverging, checked_only, changes, assignments, unchanged_shared_refs });

}

/// Stage 8d driver: records checked residual sites and evaluates every conditional join
/// via Stages 8d1 and 8d2.
pub(super) fn collect_conditional_joins<'e, 'a, 'bwf, 'tcx>(
    eval: &mut StateEval<'e, 'a, 'bwf, 'tcx>,
    arms: &mut ArmsAndLegs<'tcx>,
    out_rows: &mut [Row],
) -> (BTreeMap<Span, bool>, rustc_data_structures::fx::FxIndexMap<rustc_hir::HirId, Join>) {
    let env = eval.env;
    let tcx = env.tcx;
    let body = env.body;
    let cx = env.cx;
    let checked = env.checked;
    let switches = env.switches;
    let residual_site = |at: Location| env.residual_site(at);
    let residual_runs = |call: Location| env.residual_runs(call);
    // A residual site can be lowered more than once. Suppress its drop
    // wording only when none of the checked copies can execute.
    let mut residual_sites = BTreeMap::<_, bool>::new();
    for &bb in checked {
        let TerminatorKind::Call { func, .. } = &body[bb].terminator().kind else { continue };
        if is_residual_conversion(tcx, func) {
            if let Some((call, site)) = residual_site(body.terminator_loc(bb)) {
                *residual_sites.entry(site).or_default() |= residual_runs(call);
            }
        }
    }

    let branch_spans = &arms.branch_spans;
    // Read the MIR continuation before its first store or drop.
    let mut joins = rustc_data_structures::fx::FxIndexMap::default();
    let boundaries = crate::facts::control::conditional_joins(tcx, body, &cx.rows, &branch_spans.conditionals,
        &checked, &cx.names.bindings, &switches);
    // Conditionals the span patterns miss get the join their arms'
    // completion edges prove. Only those arms' edges (and an implicit
    // else's test edge) enter it.
    let completed = crate::facts::control::completion_joins(tcx, body, &cx.rows, &branch_spans.conditionals,
        &checked, &switches, &boundaries);
    let boundaries: Vec<_> = boundaries.into_iter().chain(completed.iter().map(|&(id, at, _)| (id, at))).collect();

    for (id, at) in boundaries.iter().copied() {
        if let Some(jr) = collect_conditional_join_region(eval, arms, out_rows, &boundaries, &completed, id, at) {
            analyze_conditional_join_changes(eval, arms, jr, &mut joins);
        }
    }
    (residual_sites, joins)
}

/// Stage 8e: samples `segment_points`, `boundary_points`, and leg-transition snapshots
/// across all effect coordinates, two-phase activations, temporaries, and shared cleanups.
pub(super) fn collect_segment_and_boundary_points<'e, 'a, 'bwf, 'tcx>(
    eval: &mut StateEval<'e, 'a, 'bwf, 'tcx>,
    arms: &mut ArmsAndLegs<'tcx>,
    rows_dead: &RowsAndDead,
    joins: &rustc_data_structures::fx::FxIndexMap<rustc_hir::HirId, Join>,
    loops: &rustc_data_structures::fx::FxIndexMap<rustc_hir::HirId, LoopState>,
) -> (BTreeMap<SegmentPoint, State>, BTreeMap<SegmentPoint, State>) {
    let env = eval.env;
    let flags = eval.flags;
    let cols = eval.cols;
    let tcx = env.tcx;
    let body = env.body;
    let cx = env.cx;
    let checked = env.checked;
    let call_relationships = &eval.pol_data.call_relationships;
    let loans = &eval.loans_data.loans;
    let activation = &eval.loans_data.activation;
    let temps = &eval.events_data.temps;
    let scope_ends = &eval.events_data.scope_ends;
    let storage_entries = &eval.events_data.storage_entries;
    let synthetic_locals = &eval.events_data.synthetic_locals;
    let synthetic_cleanup = &eval.events_data.synthetic_cleanup;
    let terminal_points = &eval.events_data.terminal_points;
    let synthetic_lenders = &eval.lookups.synthetic_lenders;
    let out_rows = &rows_dead.out_rows;
    let arm_boundaries = &arms.arm_boundaries;
    let paths = &arms.paths;
    let guard_edges = &arms.guard_edges;
    let legs = &mut arms.legs;
    let executes_at = |block| env.executes_at(block);
    let executed_successors = |loc: Location| env.executed_successors(loc);
    let drop_route = |loc: Location, exits: &[(usize, Location)]| env.drop_route(loc, exits);
    let arm_paths = |locations: &[Location]| arm_paths_for(env, flags, cols, guard_edges, locations);
    let mut state_at = |exits: &[Location], after: bool, imaginary: bool, runtime: Option<&[Location]>,
                        adjacent: Option<&BTreeMap<Location, Location>>, point: Option<SegmentPoint>| -> State {
        eval.state_at(exits, after, imaginary, runtime, adjacent, point)
    };
    let _ = (activation, drop_route, scope_ends, storage_entries, synthetic_locals, terminal_points, synthetic_lenders, arm_boundaries);
    // Keep the same compiler coordinates for owners, fields and references.
    let mut points = BTreeSet::from([SegmentPoint::Before(Location::START)]);
    // A loop without a normal continuation can have no operation at
    // its closing brace. A borrow still carried on a backedge there
    // must not disappear at the preceding use. Sample rustc's actual
    // before-state on every natural backedge. Explicit jumps retain
    // their own written row.
    let mut recurrent_rows = BTreeMap::new();
    for (&id,lp) in loops {
        // A value break may hand its result straight to a call or
        // assignment. Such a loop need not have a separate continuation
        // row, but its closing brace is on an exit, not the backedge.
        if lp.continuation.is_some() || lp.head.lent.is_empty()
            || lp.edges.iter().any(|e| e.runs && matches!(e.kind, LoopEdgeKind::Break | LoopEdgeKind::Exhaustion))
            || !tcx.typeck(id.owner).node_type_opt(id).is_some_and(|ty|ty.is_never()) {continue}
        let span=tcx.hir_span(id);
        if span.from_expansion(){continue}
        for e in &lp.edges {
            if !e.runs || !matches!(e.kind, LoopEdgeKind::Backedge) || e.state.lent.is_empty(){continue}
            let at=SegmentPoint::Before(e.from);
            let row=if e.jump.is_some(){cx.r.line_lo(cx.r.span_of(e.from))}else{cx.r.line_hi(span)};
            recurrent_rows.insert(at,row);
            points.insert(at);
            points.insert(SegmentPoint::Before(lp.at));
        }
    }
    points.extend(call_relationships.calls.iter()
        .filter(|call| call.kind.is_callable() && call.can_return)
        .filter_map(|call| {
            let TerminatorKind::Call { target: Some(target), .. } =
                body[call.location.block].terminator().kind else { return None };
            (crate::facts::graph::incoming(body, target) == [call.location.block])
                .then_some(SegmentPoint::After(call.location))
        }));
    points.extend(loans.iter().filter(|loan| loan.whole.len() > 1)
        .filter_map(|loan| loan.issue.map(SegmentPoint::Before)));
    for row in out_rows {
        let effects: Vec<_> = row.facts.iter().filter(|e| e.drop_route == DropRoute::Normal).collect();
        // A transfer and a release on its outgoing edge are distinct
        // drawing boundaries even when they share one MIR instruction.
        let transfer_releases = effects.iter().any(|e| matches!(e.fact, Fact::Copy { .. } | Fact::Move { .. }))
            && effects.iter().any(|e| matches!(e.fact, Fact::BorrowEnd { .. } | Fact::HoldEnd { .. }));
        if !transfer_releases && !effects.first().is_some_and(|first| effects.iter().any(|e| e.location != first.location)) {
            continue;
        }
        for event in effects {
            let at = event.occurrence.at;
            points.extend([SegmentPoint::Before(at), SegmentPoint::After(at)]);
            if let Some(to) = event.occurrence.successor {
                points.insert(SegmentPoint::Edge { from: at, to });
            }
            if let Fact::Borrow { loan, .. } = event.fact {
                if let Some(&activation) = activation.get(&loan) {
                    points.insert(SegmentPoint::After(activation));
                }
            }
        }
    }
    // A projected operand of an aggregate can have a mark on a
    // different display row from the aggregate's MIR instruction.
    for row in out_rows {
        for event in &row.facts {
            let at = event.occurrence.at;
            if matches!(event.fact, Fact::Move { .. })
                && body[at.block].statements.get(at.statement_index).is_some_and(|stmt|
                    matches!(&stmt.kind, StatementKind::Assign(assign) if
                        matches!(&assign.1, Rvalue::Aggregate(_, operands) if operands.iter()
                            .any(|op| matches!(op, Operand::Move(p) if !p.projection.is_empty())))))
            {
                points.insert(SegmentPoint::After(at));
            }
        }
    }
    points.extend(terminal_points.values().flatten().map(|&at| SegmentPoint::Before(at)));
    // A receipt, transfer or release anchors a display window even when
    // it is the only effect on its source row.
    let whole_loans: BTreeSet<_> = loans.iter().filter(|loan| !loan.whole.is_empty())
        .map(|loan| loan.loan).collect();
    let window_only_points: BTreeSet<_> = out_rows.iter().flat_map(|row| &row.facts)
        .filter(|event| event.drop_route == DropRoute::Normal)
        .filter_map(|event| {
            let at = event.occurrence.at;
            match event.fact {
                Fact::Init { .. } | Fact::Move { .. } if event.changed_local()
                    .is_some_and(|local| body.local_decls[local].is_user_variable()) => Some(SegmentPoint::After(at)),
                Fact::BorrowEnd { loan, .. } if whole_loans.contains(&loan) =>
                    Some(SegmentPoint::Edge { from: at, to: event.occurrence.successor? }),
                _ => None,
            }
        }).chain(out_rows.iter().flat_map(|row| &row.facts)
            .filter(|event| event.drop_route == DropRoute::Normal
                && match event.fact {
                    Fact::Move { .. } => event.changed_local()
                        .is_some_and(|local| body.local_decls[local].is_user_variable()),
                    Fact::BorrowEnd { .. } | Fact::HoldEnd { .. } =>
                        !event.end_places.is_empty() || !event.wording_end_places.is_empty(),
                    _ => false,
                })
            .map(|event| SegmentPoint::Before(event.occurrence.at)))
        .chain(loans.iter().flat_map(|loan| &loan.holder_stores)
            .filter(|store| store.complete && !store.place.projection.is_empty())
            .map(|store| SegmentPoint::After(store.occurrence.at)))
        .chain(scope_ends.initialized_inputs())
        .filter(|point| !points.contains(point)).collect();
    // Keep the samples used to find state transitions separate from those
    // used to order marks.
    let mut row_plan_points = out_rows.iter().flat_map(|row| &row.facts)
        .filter(|event| event.drop_route == DropRoute::Normal)
        .flat_map(|event| {
            let at = event.occurrence.at;
            [Some(SegmentPoint::Before(at)), Some(SegmentPoint::After(at)),
                event.occurrence.successor.map(|to| SegmentPoint::Edge { from: at, to })]
                .into_iter().flatten()
        }).collect::<BTreeSet<_>>();
    // (rtfix1 F1: a two-phase borrow activates where MIR uses it, which
    // can be later on the row than the row's last effect, `self.item.as_mut()`
    // reserves at the reborrow and activates at the call. The line below
    // the row starts after the activation, where the place is mutably
    // borrowed, no longer only reserved.)
    row_plan_points.extend(out_rows.iter().flat_map(|row| &row.facts)
        .filter(|event| event.drop_route == DropRoute::Normal)
        .filter_map(|event| match event.fact {
            Fact::Borrow { loan, .. } => activation.get(&loan).map(|&at| SegmentPoint::After(at)),
            _ => None,
        }));
    row_plan_points.extend(storage_entries.iter().flat_map(|&at|
        [SegmentPoint::Before(at), SegmentPoint::After(at)]));
    row_plan_points.extend(scope_ends.inputs());
    legs.record_flow(body, |from, to| executed_successors(from).contains(&to));
    #[cfg(test)]
    legs.record_cleanup_releases(body, &out_rows, &scope_ends,
        |from, to| executed_successors(from).contains(&to));
    let exit_sites: BTreeSet<_> = cx.rows.exit_site.values().copied()
        .chain(cx.rows.shared_exits.values().flatten().map(|&(_, at)| at))
        .chain(call_relationships.calls.iter().filter(|call| !call.can_return).map(|call| call.location))
        .collect();
    legs.terminals = exit_sites.into_iter().filter_map(|at| {
        if !executes_at(at.block) { return None; }
        let row = *cx.rows.row.get(&at)?;
        let path = arm_paths(&[at]).pop()?;
        (!path.is_empty()).then_some((row, path, SegmentPoint::Before(at)))
    }).collect();
    row_plan_points.extend(legs.terminals.iter().map(|(_, _, point)| *point));
    row_plan_points.extend(joins.values().flat_map(|join| join.changes.values())
        .filter_map(|change| change.result_store)
        .map(SegmentPoint::After));
    row_plan_points.extend(joins.values().flat_map(|join| join.assignments.keys()
        .filter_map(|column| join.assignment_input(column))
        .map(|(from, to)| SegmentPoint::Edge { from, to })));
    for &at in cx.rows.row.keys() {
        if let Some(StatementKind::StorageDead(local)) =
            body[at.block].statements.get(at.statement_index).map(|stmt| &stmt.kind)
        {
            if executes_at(at.block) && !cx.rows.exit_only.contains(&at)
                && (cx.names.locals.contains_key(local) || synthetic_locals.contains(local))
            {
                row_plan_points.extend([SegmentPoint::Before(at), SegmentPoint::After(at)]);
            }
        }
    }
    let mut synthetic_points = BTreeSet::new();
    for temp in temps {
        if !synthetic_locals.contains(&temp.local) { continue; }
        synthetic_points.extend(temp.created_at.iter().copied().map(SegmentPoint::After));
        synthetic_points.extend(temp.moves.iter().map(|transfer| SegmentPoint::After(transfer.at)));
        synthetic_points.extend(temp.root_ends.values().flat_map(|ends| ends.keys())
            .map(|end| SegmentPoint::Before(end.at)));
    }
    for event in out_rows.iter().flat_map(|r| &r.facts) {
        match &event.fact {
            Fact::TempDrop { .. } if event.drop_route != DropRoute::Unwind => {
                synthetic_points.insert(SegmentPoint::Before(event.occurrence.at));
            }
            Fact::BorrowEnd { loan, .. } if synthetic_lenders.contains_key(loan) => {
                if let Some(to) = event.occurrence.successor {
                    synthetic_points.insert(SegmentPoint::Edge { from: event.occurrence.at, to });
                }
            }
            Fact::Borrow { loan, .. } if synthetic_lenders.contains_key(loan) => {
                synthetic_points.insert(SegmentPoint::After(event.occurrence.at));
            }
            _ => {}
        }
    }
    for ((drop, _), inputs) in synthetic_cleanup {
        synthetic_points.extend([SegmentPoint::Before(*drop), SegmentPoint::After(*drop)]);
        synthetic_points.extend(inputs.keys().copied());
    }
    let window_only_points: BTreeSet<_> = window_only_points.into_iter()
        .chain(synthetic_points.into_iter().filter(|point| !points.contains(point))).collect();
    let mut segment_points = BTreeMap::new();
    points.extend(window_only_points.iter().copied());
    let effect_points: BTreeSet<_> = points.union(&row_plan_points).copied().collect();
    let mut boundary_points = BTreeMap::new();
    use crate::facts::legs::{Boundary, Cleanup, Incoming, Sample};
    let group_edges = |edges: &mut dyn Iterator<Item = (crate::facts::SourceArm, SegmentPoint)>| {
        let mut groups = BTreeMap::<_, Vec<_>>::new();
        for (arm, point) in edges { groups.entry(point).or_default().push(arm); }
        groups
    };
    let entry_edges = group_edges(&mut legs.entries());
    let exit_edges = group_edges(&mut legs.exits());
    let mut join_points = BTreeMap::<_, Vec<_>>::new();
    for (&branch, join) in joins {
        join_points.entry(join.at).or_default().push(branch);
    }
    for &point in entry_edges.keys().chain(exit_edges.keys()) {
        if let SegmentPoint::Edge { from, .. } = point {
            row_plan_points.extend([SegmentPoint::Before(from), point]);
        }
    }
    let path_at = |at| paths.get(&at).cloned().unwrap_or_else(|| arm_paths(&[at]).pop().unwrap());
    let incoming_legs = |edge, from| {
        let path = path_at(from);
        entry_edges.get(&edge).or_else(|| exit_edges.get(&edge)).map_or_else(|| vec![path.clone()], |arms| {
            arms.iter().map(|&arm| crate::facts::legs::on_arm(path.clone(), arm)).collect()
        })
    };
    for (block, data) in body.basic_blocks.iter_enumerated() {
        if data.is_cleanup || !executes_at(block) { continue; }
        let to = block.start_location();
        let histories = crate::facts::graph::incoming(body, block).iter().flat_map(|&pred| {
            let from = body.terminator_loc(pred);
            let edge = SegmentPoint::Edge { from, to };
            executed_successors(from).contains(&to).then(|| incoming_legs(edge, from))
                .into_iter().flatten().map(move |leg| Incoming { edge, leg })
        }).collect();
        legs.shared_target(body, block, histories);
    }
    row_plan_points.extend(legs.incoming.values().flat_map(|target| target.histories.iter().map(|history| history.edge)));
    for point in points.iter().copied().chain(row_plan_points.difference(&points).copied()) {
        let call_result = |at: Location| {
            (at == body.terminator_loc(at.block)).then(|| body[at.block].terminator())
                .and_then(|term| match term.kind {
                    TerminatorKind::Call { target: Some(target), .. }
                        if crate::facts::graph::incoming(body, target) == [at.block] => Some(target.start_location()),
                    _ => None,
                })
        };
        let (at, after) = match point {
            SegmentPoint::Before(at) => (at, false),
            SegmentPoint::After(at) => call_result(at).map_or((at, true), |to| (to, false)),
            SegmentPoint::Edge { from, to } if call_result(from) == Some(to) => (to, false),
            SegmentPoint::Edge { from, .. } => (from, true),
        };
        let boundary = if after { point } else { SegmentPoint::Before(at) };
        let cells = if points.contains(&point) { &mut segment_points } else { &mut boundary_points };
        cells.insert(point, state_at(&[at], after, false, None, None, Some(boundary)));
        let from = match point {
            SegmentPoint::Before(at) | SegmentPoint::After(at) => at,
            SegmentPoint::Edge { from, .. } => from,
        };
        // A jump to a labelled block's continuation can have the
        // entire block as its span, on both break and fallthrough.
        // Its arrival belongs at the closing brace. At the label no
        // arm has executed. Jump sites with their own spans stay put.
        let output_row = || {
            let span = body.source_info(from).span;
            if matches!(point, SegmentPoint::Edge { .. })
                && arms.branch_spans.labeled.contains(&span)
                && body.terminator_loc(from.block) == from
                && matches!(body[from.block].terminator().kind, TerminatorKind::Goto { .. })
                && crate::text_oracle::v2::enabled()
            {
                Some(cx.r.line_hi(span))
            } else {
                cx.rows.row.get(&from).copied()
            }
        };
        let path = path_at(from);
        let input = SegmentPoint::Before(from);
        let effect = effect_points.contains(&point) && point != input;
        if let SegmentPoint::Edge { to, .. } = point {
            if !executed_successors(from).contains(&to) { continue; }
            if let Some(entries) = entry_edges.get(&point) {
                for &arm in entries {
                    let row = arm_boundaries.get(&arm.branch).and_then(|arms| arms.get(&arm.index))
                        .and_then(|arm| arm.entry_row).or_else(|| cx.rows.row.get(&to).copied());
                    if let Some(row) = row {
                        legs.samples.push(Sample { row, leg: crate::facts::legs::on_arm(path.clone(), arm),
                            boundary: Boundary::ArmEntry(arm), input, output: point, effect });
                    }
                }
                continue;
            }
            if let Some(exits) = exit_edges.get(&point) {
                let target = path_at(to);
                for &arm in exits {
                    if let Some(row) = output_row() {
                        // The predecessor may be bookkeeping in a folded
                        // continuation. The edge still belongs to its arm.
                        let history = if path.contains(&arm) { &path } else { &target };
                        legs.samples.push(Sample { row, leg: crate::facts::legs::on_arm(history.clone(), arm),
                            boundary: Boundary::ArmExit(arm), input, output: point, effect });
                    }
                }
                if !exits.iter().any(|arm| path.contains(arm)) { continue; }
            }
            if !path_at(to).iter().all(|arm| path.contains(arm)) { continue; }
        }
        let Some(row) = recurrent_rows.get(&point).copied().or_else(output_row) else { continue };
        if !executes_at(from.block) || cx.rows.exit_only.contains(&from) { continue; }
        if !exit_edges.get(&point).is_some_and(|exits| exits.iter().any(|arm| path.contains(arm))) {
            let data = &body[from.block];
            let cleanup = match data.statements.get(from.statement_index) {
                Some(stmt) => matches!(stmt.kind, StatementKind::StorageDead(_)),
                None => matches!(data.terminator().kind, TerminatorKind::Drop { .. }),
            };
            let boundary = if cleanup { Boundary::Cleanup(from) } else {
                join_points.get(&from).and_then(|branches| branches.first())
                    .filter(|_| point == input).map_or(Boundary::Row(row), |&branch| Boundary::Join(branch))
            };
            legs.samples.push(Sample { row, leg: path, boundary, input, output: point, effect });
        }
    }
    // (Trial: a state on every edge, also in code that never runs. No
    // sample, so the drawing keeps its own.)
    if crate::facts::graph_lines::enabled() {
        use crate::facts::graph::View;
        let checked = View::CheckedNormal.visible(body);
        for (block, data) in body.basic_blocks.iter_enumerated().filter(|(b, _)| checked.contains(b)) {
            let runs = executes_at(block);
            for statement_index in 0..=data.statements.len() {
                let at = Location { block, statement_index };
                let mut points: BTreeMap<SegmentPoint, bool> = executed_successors(at).into_iter().filter(|_| runs)
                    .map(|to| (SegmentPoint::Edge { from: at, to }, false)).collect();
                let all: Vec<Location> = if statement_index < data.statements.len() { vec![at.successor_within_block()] }
                    else { View::CheckedNormal.successors(body, block).into_iter().map(|b| b.start_location()).collect() };
                for to in all.into_iter().filter(|to| checked.contains(&to.block) && !(runs && executes_at(to.block))) {
                    points.insert(SegmentPoint::Edge { from: at, to }, true);
                }
                if statement_index == 0 { points.insert(SegmentPoint::Before(at), !runs); }
                for (point, imaginary) in points {
                    if segment_points.contains_key(&point) || boundary_points.contains_key(&point) { continue; }
                    let after = matches!(point, SegmentPoint::Edge { .. });
                    boundary_points.insert(point, state_at(&[at], after, imaginary, None, None, Some(point)));
                }
            }
        }
    }
    legs.samples.sort_by_key(|sample| match sample.output {
        SegmentPoint::Before(at) => (cx.rows.order(at), 0, at),
        SegmentPoint::After(at) => (cx.rows.order(at), 1, at),
        SegmentPoint::Edge { from, to } => (cx.rows.order(from), 2, to),
    });
    // Keep the checked histories of a shared cleanup even when the
    // executable drop view has already discarded an imaginary edge.
    for &at in cx.rows.row.keys() {
        let data = &body[at.block];
        let place = match data.statements.get(at.statement_index) {
            Some(stmt) => match stmt.kind {
                StatementKind::StorageDead(local) => Place::from(local),
                _ => continue,
            },
            None => match data.terminator().kind {
                TerminatorKind::Drop { place, .. } => place,
                _ => continue,
            },
        };
        if !(cx.names.locals.contains_key(&place.local) || synthetic_locals.contains(&place.local))
            || !checked.contains(&at.block) || data.is_cleanup {
            continue;
        }
        let successor = cx.r.real_succs(at).into_iter().next();
        let effect = Occurrence { at, exit: None, successor };
        let place_key = PlaceId::new(tcx, place);
        let edges = temporaries::shared_cleanup_edges(body, place, at, |from, _| checked.contains(&from));
        for (from, to) in edges {
            let Some(&row) = cx.rows.row.get(&to) else { continue };
            let incoming = SegmentPoint::Edge { from, to };
            let leg = path_at(to);
            let runs = executed_successors(from).contains(&to);
            let state = state_at(&[from], true, !runs, None, None, Some(incoming));
            for history in incoming_legs(incoming, from) {
                legs.cleanup.entry(at).or_default().push(Cleanup {
                    place: place_key.clone(), effect, incoming, leg: leg.clone(), history, row, runs, cells: state.clone(),
                });
            }
        }
    }

    (segment_points, boundary_points)
}

/// Stage 8f: resolves repoint origins, inline holder ends, `for`-loop iterator drop sites,
/// D5 loop drop-flag scope ends, value flow, closure capture loans, and checked join causes.
#[allow(clippy::too_many_arguments)]
pub(super) fn finalize_body_facts<'a, 'bwf, 'tcx>(
    env: &BodyEnv<'a, 'bwf, 'tcx>,
    pol_data: &mut PoloniusData<'tcx>,
    loans_data: &mut LoansData<'a, 'tcx>,
    stores: &'a crate::facts::repoints::IncomingStores<'a, 'tcx>,
    direct: &DirectHolders<'a, 'tcx>,
    holders_data: &mut HoldersData<'tcx>,
    events_data: &mut EventsData<'tcx>,
    lookups: &super::state::StateLookups<'a, 'tcx>,
    arms: &ArmsAndLegs<'tcx>,
    rows_dead: &mut RowsAndDead,
    loops: &rustc_data_structures::fx::FxIndexMap<rustc_hir::HirId, LoopState>,
    joins: &rustc_data_structures::fx::FxIndexMap<rustc_hir::HirId, Join>,
    inscope: &mut ResultsCursor<'bwf, 'tcx, Borrows<'bwf, 'tcx>>,
) -> FinalBodyExtras {
    let tcx = env.tcx;
    let bwf = env.bwf;
    let body = env.body;
    let def_id = env.def_id;
    let typing_env = env.typing_env;
    let cx = env.cx;
    let runs = env.runs;
    let constant_refs = env.constant_refs;
    let table = bwf.location_table.as_ref();
    let executes_at = |block| env.executes_at(block);
    let ldom = |a: Location, b: Location| env.ldom(a, b);
    let mut for_loops = std::mem::take(&mut pol_data.for_loops);
    let mut call_relationships = std::mem::take(&mut pol_data.call_relationships);
    let held_by = |local: Local, p: Point| pol_data.held_by(local, p);
    let held_by_place = |place: Place<'tcx>, p: Point| pol_data.held_by_place(env, place, p);
    let untracked_at = |p: Point| pol_data.untracked_at(&loans_data.unused, p);
    let taken_at = |loan: usize| pol_data.taken_at(env, loan);
    let base = pol_data.base;
    let pol = &pol_data.pol;
    let inline_holder_ends = &loans_data.inline_holder_ends;
    let loans = &mut loans_data.loans;
    let published = &holders_data.published;
    let call_holders = &mut holders_data.call_holders;
    let inherited_holders = &mut holders_data.inherited_holders;
    let region_holders = &mut holders_data.region_holders;
    let scope_ends = &mut events_data.scope_ends;
    let argument_drops = std::mem::take(&mut events_data.argument_drops);
    let synthetic_locals = &events_data.synthetic_locals;
    let terminal_calls = std::mem::take(&mut events_data.terminal_calls);
    let terminal_points = std::mem::take(&mut events_data.terminal_points);
    let item_moves = &lookups.item_moves;
    let synthetic_lenders = &lookups.synthetic_lenders;
    let legs = &arms.legs;
    let out_rows = &mut rows_dead.out_rows;
    let _ = (typing_env, stores, direct, base, synthetic_locals, item_moves, synthetic_lenders);
    // NLL may have already released the old value at a later reassignment.
    // Find the stores that actually reach the write, stopping on each path
    // at its first definition. Record the loans at that definition, when
    // the value was produced, rather than their liveness at the overwrite.
    let has_repoints = out_rows.iter().flat_map(|r| &r.facts).any(|e| matches!(e.fact, Fact::Repoint { .. }));
    if let Some(t) = table.filter(|_| has_repoints) {
        let carried = |src, at| held_by_place(src, at).into_iter()
            .filter(|id| published.contains(id)).collect::<BTreeSet<_>>();
        for e in out_rows.iter_mut().flat_map(|r| &mut r.facts) {
            let Fact::Repoint { definitions, reaching, maybe_uninitialized, old, new, .. } = &mut e.fact else { continue };
            let loc = e.occurrence.at;
            let Some(stmt) = body[loc.block].statements.get(loc.statement_index) else { continue };
            let StatementKind::Assign(write) = &stmt.kind else { continue };
            let Some(slot) = stores.slot_before(loc, write.0) else { continue; };
            let incoming = stores.definitions(loc, slot);
            *maybe_uninitialized = incoming.uninitialized;
            definitions.extend(incoming.sites);
            if incoming.unknown || incoming.argument { continue; }
            if !executes_at(loc.block) { continue; }
            let origins = direct.reaching(definitions, slot);
            if origins.unknown { continue; }
            let mut ids = origins.loans;
            if slot.projection.is_empty() {
                // The local repoint layout also tracks the original
                // restriction kept by a reborrow of the entire reference.
                ids.extend(origins.retained.into_keys());
            }
            for (next, place) in origins.calls {
                ids.extend(carried(place, t.start_index(next)));
            }
            if !slot.projection.is_empty() {
                inscope.seek_before_primary_effect(loc);
                let mut live: BTreeSet<_> = inscope.get().iter().collect();
                live.extend(untracked_at(t.start_index(loc)));
                old.extend(ids.iter().copied().filter(|id| live.contains(&BorrowIndex::from_usize(*id)) && !new.contains(id)));
            }
            *reaching = Some(ids.into_iter().collect());
        }
    }
    let function_body_start = (!tcx.is_closure_like(def_id)).then(|| {
        let hir = tcx.hir_body_owned_by(def_id.expect_local());
        let (row, col) = tcx.row_col_at(hir.value.span.lo());
        (row.0, col)
    });
    if let Some(t) = table {
        for it in &mut for_loops {
            let storage = Place::from(it.storage);
            let term = body[it.next.block].terminator();
            if let TerminatorKind::Call { args, .. } = &term.kind {
                if let Some(receiver) = args[0].node.place() {
                    it.loans = held_by_place(receiver, t.start_index(it.next)).intersection(&published).copied().collect();
                }
            }
            let TerminatorKind::Call { args: head, .. } = &body[it.constructor.block].terminator().kind else { continue };
            it.head_loan_retained = it.head.as_ref().and_then(|h| h.borrow_at)
                .is_some_and(|at| it.loans.iter().any(|id| taken_at(*id) == Some(at)));
            // A custom conversion can return an unrelated referent even if its
            // signature ties the item's lifetime to the input.
            if !it.identity && !it.collection {
                it.opaque_item_loans.extend(&it.loans);
            }
            let head_span = head[0].span;
            for data in body.basic_blocks.iter() {
                let term = data.terminator();
                let site = term.source_info.span;
                if !head_span.contains(site) || site.desugaring_kind().is_some() { continue; }
                let TerminatorKind::Call { func, destination, target: Some(target), .. } = &term.kind else { continue };
                let ret = held_by_place(*destination, t.start_index(Location { block: *target, statement_index: 0 }));
                let carried: BTreeSet<_> = ret.intersection(&published).copied().collect();
                if carried.is_empty() { continue; }
                let callee = func.const_fn_def();
                if !callee.is_some_and(|(def, types)| crate::facts::iterators::preserves_items(tcx, typing_env, def, types)) {
                    it.opaque_item_loans.extend(it.loans.intersection(&carried));
                }
            }
            for binding in &mut it.bindings {
                binding.loans = held_by(binding.local, t.mid_index(binding.at)).intersection(&published).copied().collect();
                let Some(&at) = item_moves.get(&(it.storage, binding.at)) else { continue };
                // The holder end is on the move's own edge. A loan merely
                // present in both types need not be represented by this end.
                let edges = out_rows.iter().flat_map(|row| row.facts.iter().map(move |e| (row.line, e)))
                    .chain(inline_holder_ends.iter().map(|(row, e)| (*row, e)));
                for (_, e) in edges {
                    if e.occurrence.at != at { continue; }
                    let Fact::HoldEnd { loan, .. } = e.fact else { continue };
                    if !binding.loans.contains(&loan) || !it.loans.contains(&loan)
                        || !e.end_places.iter().any(|p| p.local == binding.local.index() && p.projection.is_empty()) {
                        continue;
                    }
                    let Some(to) = e.occurrence.successor else { continue };
                    if held_by_place(storage, t.start_index(to)).contains(&loan) {
                        binding.handoffs.push(IteratorHandoff {
                            loan, occurrence: e.occurrence,
                            next_on_all_paths: crate::facts::iterators::proceeds_to_next(body, to, it.next),
                        });
                        binding.consumed = Some(at);
                    }
                }
            }
        }
    }
    for it in &mut for_loops {
        for row in out_rows.iter() {
            for ev in row.facts.iter().filter(|ev| ev.changed_local() == Some(it.storage) && matches!(ev.fact, Fact::TempDrop { .. })) {
                let exit = ev.occurrence.exit;
                let after_item = exit.and_then(|exit| {
                    let mut items = row.facts.iter().filter_map(|item| {
                        let Fact::Drop { path, how: DropHow::Drops, .. } = &item.fact else { return None };
                        let local = item.changed_local()?;
                        (cx.names.locals.get(&local) == Some(path) && item.occurrence.exit == Some(exit)
                            && it.bindings.iter().any(|b| b.local == local)
                            && crate::facts::iterators::drops_before(body, item.occurrence.at.block, ev.occurrence.at.block)).then_some(path)
                    });
                    let item = items.next()?;
                    items.next().is_none().then(|| item.clone())
                });
                it.drops.push(IteratorDrop { occurrence: ev.occurrence, after_item });
            }
        }
    }
    // D5: a drop-flag scope end that only one loop's exits reach. Each exit
    // either leaves the place holding its value (the flag is set, the end
    // drops it) or moved (the flag is clear, nothing is dropped there).
    for (name, end) in scope_ends.ends_mut() {
        if end.effect != ScopeDrop::Conditional || end.inputs.len() != 1 { continue; }
        let Some(ScopeInput::Normal { effect, .. }) = end.inputs.first() else { continue };
        let mut stack = vec![effect.at.block];
        let mut seen = BTreeSet::from([effect.at.block]);
        let mut hits = Vec::new();
        let mut reaches_entry = false;
        while let Some(b) = stack.pop() {
            if b == rustc_middle::mir::START_BLOCK { reaches_entry = true; break; }
            for &p in crate::facts::graph::incoming(body, b) {
                let exit = loops.iter().flat_map(|(id, state)| state.edges.iter().map(move |edge| (*id, edge)))
                    .find(|(_, edge)| matches!(edge.kind, LoopEdgeKind::Break | LoopEdgeKind::Exhaustion)
                        && edge.from.block == p && edge.to.block == b);
                match exit {
                    Some((id, edge)) => if !hits.contains(&(id, edge.from, edge.to)) { hits.push((id, edge.from, edge.to)); },
                    None => if seen.insert(p) { stack.push(p); },
                }
            }
        }
        let Some(&(loop_id, ..)) = hits.first() else { continue };
        if reaches_entry || hits.iter().any(|(id, ..)| *id != loop_id) { continue; }
        let source = match tcx.hir_node(loop_id) {
            rustc_hir::Node::Expr(expr) => match expr.kind {
                rustc_hir::ExprKind::Loop(_, _, source, _) => Some(source),
                _ => None,
            },
            _ => None,
        };
        let Some(state) = loops.get(&loop_id) else { continue };
        let exits: Option<Vec<LoopExitDrop>> = state.edges.iter()
            .filter(|edge| edge.runs && hits.contains(&(loop_id, edge.from, edge.to)))
            .map(|edge| {
                let drops = match edge.state.state.get(name.as_str()) {
                    Some(&Init::Own) => true,
                    Some(&Init::Moved) => false,
                    _ => return None,
                };
                let way = match (edge.kind, source) {
                    (LoopEdgeKind::Break, _) => LoopExitWay::Break(
                        tcx.row_of(tcx.hir_span(edge.jump?)).0),
                    (_, Some(rustc_hir::LoopSource::While)) => LoopExitWay::Condition,
                    (_, Some(rustc_hir::LoopSource::ForLoop)) => LoopExitWay::Exhausted,
                    _ => return None,
                };
                Some(LoopExitDrop { way, drops })
            }).collect();
        let Some(mut exits) = exits else { continue };
        exits.sort();
        exits.dedup();
        // Two exits on one line that differ (`0 => break a, _ => break`)
        // can't be told apart by their line.
        let ambiguous = exits.iter().any(|a| exits.iter().any(|b| a.way == b.way && a.drops != b.drops));
        if !ambiguous && exits.iter().any(|e| e.drops) && exits.iter().any(|e| !e.drops) {
            end.loop_exits = Some(exits);
        }
    }
    scope_ends.whole_argument_drops = argument_drops.into_iter().filter_map(|(arg, whole)| whole.then_some(arg)).collect();
    scope_ends.terminal_calls = terminal_calls;
    scope_ends.terminal_points = terminal_points;
    let value_flow = crate::facts::value_flow::collect(tcx, body, &cx.names, &runs, &cx.rows.event_row);
    let capture_loans: BTreeMap<_, _> = call_relationships.captures.iter().filter_map(|capture| {
        let issue = capture.issue?;
        let loan = bwf.borrow_set.location_map().get_index_of(&issue)?;
        Some((BorrowIndex::from_usize(loan), capture.closure))
    }).collect();
    for call in &mut call_relationships.calls {
        call.holders = call_holders.remove(&call.location);
        if !capture_loans.is_empty() {
            if let TerminatorKind::Call { target: Some(target), .. } = body[call.location.block].terminator().kind {
                inscope.seek_before_primary_effect(Location { block: target, statement_index: 0 });
                call.retained_captures.extend(inscope.get().iter().filter_map(|id| capture_loans.get(&id)));
            }
        }
    }
    if let (Some(t), Some(pol)) = (table, pol.as_ref()) {
        let capture_issues: BTreeSet<_> = call_relationships.captures.iter()
            .filter(|capture| capture.transfer == crate::facts::call_relationships::CaptureTransfer::Shared)
            .filter_map(|capture| capture.issue).collect();
        let mut call_ends = BTreeMap::<_, Vec<_>>::new();
        for event in out_rows.iter().flat_map(|row| &row.facts) {
            if let Fact::BorrowEnd { loan, .. } = &event.fact {
                call_ends.entry(event.location).or_default().push((*loan, &event.end_places));
            }
        }
        for call in call_relationships.calls.iter_mut().filter(|call| call.kind.is_callable()) {
            let TerminatorKind::Call { args, .. } = &body[call.location.block].terminator().kind else { continue };
            let Some(receiver) = args.first().and_then(|arg| arg.node.place()) else { continue };
            let borrow = crate::facts::call_wording::operand_borrow(body, call.location, receiver);
            let source = borrow.map_or(receiver, |(_, place)| place);
            let point = t.start_index(call.location);
            let live = pol.loans_in_scope_at(point);
            let capture_reaches_call = |issue| capture_issues.contains(&issue) && ldom(issue, call.location);
            call.receiver_loans = held_by_place(source, point).into_iter().filter(|&id| {
                live.contains(&BorrowIndex::from_usize(id)) && taken_at(id).is_some_and(capture_reaches_call)
            }).collect();
            for &(id, places) in call_ends.get(&call.location).into_iter().flatten() {
                let Some(issue) = taken_at(id) else { continue };
                if capture_reaches_call(issue) && places.iter().any(|place| place.local == source.local.index()) {
                    call.receiver_loans.insert(id);
                }
                call.receiver_borrow_ends |= borrow.is_some_and(|(at, _)| at == issue);
            }
        }
    }
    let leg_census = std::env::var_os("RV3_LEG_CENSUS").is_some().then(|| legs.census(
        body, &out_rows, &loans, |local| cx.names.locals.contains_key(&local) || synthetic_locals.contains(&local),
        |loan| synthetic_lenders.contains_key(&loan), executes_at,
    ));
    for loan in loans.iter_mut() {
        if let Some(holders) = inherited_holders.remove(&loan.loan) { loan.inherited_holders = holders; }
        loan.region_holder = region_holders.remove(&loan.loan);
        loan.place_phrases = loan.holders.iter().chain(&loan.direct_holders).chain(&loan.via_call).chain(&loan.direct_holder).chain(&loan.inherited_holders).chain(&loan.reference_drop_holders).chain(&loan.region_holder).chain(&loan.columns).chain(&loan.whole).chain(&loan.part_of).chain(&loan.private_fields).chain(&loan.lender_place)
            .filter_map(|place| {
                let mir = crate::facts::draw_model::mir_place(tcx, body, place)?;
                // (txfix29 C044: not a `?`'s own `val`; no keeper or holder
                // sentence names it.)
                if crate::facts::places::question_mark_binding(body, mir.local) { return None; }
                Some((place.clone(), cx.names.phrase(tcx, body, mir)?))
            }).collect();
        loan.place_words = loan.place_phrases.iter().map(|(p, ph)| (p.clone(), ph.to_plain())).collect();
    }
    let checked_joins = joins.iter().filter(|(_, j)| j.checked_only).map(|(&hir, j)| {
        let incoming: Vec<Location> = j.incoming.iter().map(|e| e.from).collect();
        (hir, crate::facts::notes::join_cause(tcx, body, &executes_at, j.at.block, &incoming, &|span| cx.r.line_lo(span)))
    }).collect();
    let constant_ref_holders = constant_refs.iter().copied().map(PlaceId::local).collect();

    let _ = (inscope, call_holders, inherited_holders, region_holders);
    pol_data.for_loops = for_loops;
    pol_data.call_relationships = call_relationships;
    FinalBodyExtras {
        function_body_start,
        value_flow,
        leg_census,
        checked_joins,
        constant_ref_holders,
    }
}
