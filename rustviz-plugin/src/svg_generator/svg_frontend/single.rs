//! The single-source renderer (#1966; the only renderer since the flip, D38).
//!
//! Draws a timeline panel from the fact layer's `DrawModel` (plus the
//! walk's labels and annotations): strokes are the model's intervals,
//! dots its boundaries, arm columns its per-place forks, arrows its
//! arrows, and the text comes from sentence templates over the boundary's
//! effects with the walk's syntax-only ingredients (`annotations.rs`).
//! It runs for every rendering: there is no other renderer to fall back to.
//!
//! It still reads these walk (2.x) inputs, which later rounds retire
//! (CR52):
//! - the RAPs of the walk's registration: a column's name, kind and flags,
//!   and `ResourceAccessPoint::drop_note` where the model has no drop note
//!   for the column's local (`BodyModel::drop_notes`, CR21, comes first);
//! - the function columns (`functions`, over `vd.external_events`);
//! - `vd.row_layout.reference_arguments`, `mem_transfers` and
//!   `call_store_notes`, keyed by the walk's event ids;
//! - the code panel's rows, which `place_external_events`
//!   (`svg_generation.rs`) lays out from the walk's events.
//!
//! It doesn't read `event_order`'s binding, the `end_placement` producers
//! or the anchor lookups.
//!
//! Layout reuses the default's rows (the code panel's row map) and column
//! positions (`compute_column_layout`), and the SVG primitives
//! (`append_line`, the dot and arrow markup, `Rv` attributes), so element
//! ids keep the `col@L{row}:{kind}:{detail}` scheme.

use crate::facts::draw_model::{BranchId, Leg};
use rustc_middle::mir::Location;
use crate::facts::graph_lines::lines::Falls;
use crate::row_space::{ModelRow, RowOf, SvgRow};
use std::collections::{BTreeMap, BTreeSet};
use super::*;
use crate::facts::effects::EffectId;
use crate::facts::draw_model::BodyModel;
use crate::facts::table::{FunctionStart, StateTable};
use crate::facts::{SegmentPoint, PlaceId};
use super::super::rv_attrs::{Identity, Stands};
use crate::facts::draw_model::sites::{PlaceIx, SiteId, SiteOrigin};

#[path = "single/render.rs"]
mod render;

/// clos1: closures drawn inline in the body they are written in.
#[path = "closure_inline.rs"]
pub(crate) mod closure_inline;

#[path = "scope.rs"]
pub(crate) mod scope;

pub(crate) struct SingleBody {
    /// Its columns from the control-flow graph (`RV3_GRAPH_LINES=1`).
    pub graph: crate::facts::graph_lines::marks::Lines,
    pub(crate) selection: crate::facts::selection::Selection,
    pub fn_line: usize,
    pub closing_line: usize,
    pub function: FunctionStart,
    pub model: BodyModel,
    /// Committed switch edges dominating each MIR block, outer first.
    pub required_arms: BTreeMap<rustc_middle::mir::BasicBlock, Leg>,
    /// clos1: for a closure drawn inline, the frame around its rows (set by
    /// the driver, `closure_inline::frame`).
    pub closure_frame: Option<closure_inline::ClosureFrame>,
    /// Where each local's scope can end at runtime (running blocks, no
    /// cleanup): its `StorageDead`s and `Drop`s, and for a parameter each
    /// `Return`. A call that never returns, or a loop nothing leaves, runs
    /// none of those after it.
    pub scope_end_sites: BTreeMap<rustc_middle::mir::Local, BTreeSet<rustc_middle::mir::Location>>,
    /// Each local's `StorageLive`s in the blocks that run: where a new
    /// lifetime of it starts.
    pub storage_starts: BTreeMap<rustc_middle::mir::Local, BTreeSet<rustc_middle::mir::Location>>,
    /// Whether a `Return` runs: the body can return to its caller.
    pub returns: bool,
    /// It has a caller: no `const` or `static`.
    pub is_fn: bool,
    /// The statements that build the value the caller gets.
    pub gives: BTreeSet<Location>,
    /// The blocks that run, with their runtime successors (`running_successors`).
    pub running: BTreeMap<rustc_middle::mir::BasicBlock, Vec<rustc_middle::mir::BasicBlock>>,
    /// Operations on statics, in MIR order.
    static_uses: Vec<StaticUse>,
    /// D58.4: the transfers into an element of a returned `vec!`'s `Vec`
    /// and the returned constants, by index (`returned_parts`).
    pub vec_elements: BTreeSet<usize>,
    pub constant_returns: BTreeSet<usize>,
    pub static_references: BTreeSet<usize>,
}

impl SingleBody {
    /// The `sites` a runtime path from `from` (after it) reaches before any
    /// of `stops`.
    fn sites_after(&self, from: rustc_middle::mir::Location, sites: &BTreeSet<rustc_middle::mir::Location>,
        stops: &BTreeSet<rustc_middle::mir::Location>) -> BTreeSet<rustc_middle::mir::Location>
    {
        use rustc_middle::mir::Location;
        let mut found = BTreeSet::new();
        // (The first site or stop in `block` at or after `start`.)
        let scan = |block, start: usize, found: &mut BTreeSet<Location>| -> bool {
            let site = sites.range(Location { block, statement_index: start }..).next().filter(|s| s.block == block);
            let stop = stops.range(Location { block, statement_index: start }..).next().filter(|s| s.block == block);
            match (site, stop) {
                (Some(site), Some(stop)) if stop < site => false,
                (Some(site), _) => { found.insert(*site); false }
                (None, Some(_)) => false,
                (None, None) => true,
            }
        };
        if !scan(from.block, from.statement_index + 1, &mut found) { return found; }
        let (mut seen, mut queue) = (BTreeSet::new(), self.running.get(&from.block).cloned().unwrap_or_default());
        while let Some(b) = queue.pop() {
            if !seen.insert(b) { continue; }
            if scan(b, 0, &mut found) { queue.extend(self.running.get(&b).into_iter().flatten().copied()); }
        }
        found
    }
}

/// Only a unique compiler local identifies a displayed column unambiguously.

impl SingleBody {

}

impl SingleBody {

}

/// s4fix1 (Class 5a): map each MIR location inside a match arm's guard to its
/// `(BranchId, arm_index)`, and for each guarded arm find every other arm
/// index of the same `match` that can be entered from the match's pattern
/// switches without ever running that guard.
fn guard_arm_info<'tcx>(
    tcx: rustc_middle::ty::TyCtxt<'tcx>,
    body: &rustc_middle::mir::Body<'tcx>,
    facts: &crate::facts::BodyFacts,
) -> (BTreeMap<Location, (BranchId, usize)>, BTreeMap<(BranchId, usize), BTreeSet<usize>>,
      BTreeMap<(BranchId, usize), (BTreeSet<rustc_middle::mir::BasicBlock>, Option<String>)>, BTreeSet<Location>) {
    use rustc_middle::mir::{BasicBlock, TerminatorKind};
    use rustc_utils::BodyExt;
    let in_guard_expr = |id: rustc_hir::HirId, span: rustc_span::Span| -> bool {
        if let rustc_hir::Node::Arm(a) = tcx.hir_node(id) {
            if a.guard.is_some_and(|g| g.span.contains(span)) {
                return true;
            }
        }
        let mut child = id;
        for (parent, node) in tcx.hir_parent_iter(id) {
            match node {
                rustc_hir::Node::Arm(a) => return a.guard.is_some_and(|g| g.hir_id == child),
                rustc_hir::Node::Expr(e) if matches!(e.kind, rustc_hir::ExprKind::Closure(..)) => return false,
                _ => child = parent,
            }
        }
        false
    };
    let arm_body_of = |id: rustc_hir::HirId, target_branch: rustc_hir::HirId| -> Option<usize> {
        let mut child = id;
        let mut arm_hir = None;
        for (parent, node) in tcx.hir_parent_iter(id) {
            match node {
                rustc_hir::Node::Arm(a) if a.body.hir_id == child => arm_hir = Some(parent),
                rustc_hir::Node::Arm(_) => arm_hir = None,
                rustc_hir::Node::Expr(e) if parent == target_branch => {
                    if let rustc_hir::ExprKind::Match(_, arms, _) = e.kind {
                        return arm_hir.and_then(|ah| arms.iter().position(|a| a.hir_id == ah));
                    }
                    return None;
                }
                rustc_hir::Node::Expr(e) if matches!(e.kind, rustc_hir::ExprKind::Closure(..)) => return None,
                _ => {}
            }
            child = parent;
        }
        None
    };
    let mut guard_arm: BTreeMap<Location, (BranchId, usize)> = BTreeMap::new();
    let mut guard_blocks: BTreeMap<(BranchId, usize), (rustc_hir::HirId, BTreeSet<BasicBlock>)> = BTreeMap::new();
    let mut any_guard_switch: BTreeSet<BasicBlock> = BTreeSet::new();
    for (bb, data) in body.basic_blocks.iter_enumerated() {
        for idx in 0..=data.statements.len() {
            let loc = Location { block: bb, statement_index: idx };
            let hir = body.location_to_hir_id(loc);
            let span = body.source_info(loc).span;
            if let Some(arm) = crate::facts::guarded_arm_attempt(tcx, hir, span) {
                let key = (crate::facts::draw_model::branch_key(arm.branch), arm.index);
                guard_arm.insert(loc, key.clone());
                if in_guard_expr(hir, span) {
                    guard_blocks.entry(key).or_insert_with(|| (arm.branch, BTreeSet::new())).1.insert(bb);
                    if idx == data.statements.len() {
                        any_guard_switch.insert(bb);
                    }
                }
            }
        }
    }
    let real_succs = |bb: BasicBlock| -> Vec<BasicBlock> {
        let term = body.basic_blocks[bb].terminator();
        let raw: Vec<BasicBlock> = match &term.kind {
            TerminatorKind::SwitchInt { discr, targets } => {
                let exhaustive = {
                    let discr_local = discr.place().and_then(|p| p.as_local());
                    let discr_ty = discr.ty(&body.local_decls, tcx);
                    let explicit = targets.iter().count();
                    if discr_ty.is_bool() && explicit >= 2 {
                        true
                    } else if let Some(dl) = discr_local {
                        body.basic_blocks[bb].statements.iter().rev().find_map(|st| {
                            let rustc_middle::mir::StatementKind::Assign(a) = &st.kind else { return None };
                            if a.0.local != dl { return None; }
                            let rustc_middle::mir::Rvalue::Discriminant(src) = a.1 else { return None };
                            let adt = src.ty(&body.local_decls, tcx).ty.ty_adt_def()?;
                            Some(adt.is_enum() && adt.variants().len() <= explicit)
                        }).unwrap_or(false)
                    } else {
                        false
                    }
                };
                if exhaustive {
                    targets.iter().map(|(_, t)| t).collect()
                } else {
                    crate::facts::graph::View::RuntimeNormal.successors(body, bb)
                }
            }
            _ => crate::facts::graph::View::RuntimeNormal.successors(body, bb),
        };
        raw.into_iter().filter(|&succ| {
            !body.basic_blocks[succ].is_cleanup
                && !matches!(body.basic_blocks[succ].terminator().kind, TerminatorKind::Unreachable)
        }).collect()
    };
    let mut bypassed_arms: BTreeMap<(BranchId, usize), BTreeSet<usize>> = BTreeMap::new();
    for ((branch_key, arm_idx), (branch_hir, gblocks)) in &guard_blocks {
        let mut past: BTreeSet<BasicBlock> = BTreeSet::new();
        let mut queue = vec![rustc_middle::mir::START_BLOCK];
        while let Some(bb) = queue.pop() {
            if !gblocks.contains(&bb) && past.insert(bb) { queue.extend(real_succs(bb)); }
        }
        let switch_blocks: BTreeSet<BasicBlock> = facts.switches.iter()
            .filter(|s| s.branch == Some(*branch_hir))
            .map(|s| s.edge.switch.block)
            .filter(|bb| !gblocks.contains(bb) && !any_guard_switch.contains(bb))
            // (A test that only a failed guard leads to is no way past it.)
            .filter(|bb| past.contains(bb))
            .collect();
        if switch_blocks.is_empty() { continue; }
        // Blocks reachable from this match's pattern switches without entering `gblocks`.
        let mut avoid_guard: BTreeSet<BasicBlock> = BTreeSet::new();
        let mut queue: Vec<BasicBlock> = switch_blocks.iter().copied().collect();
        while let Some(bb) = queue.pop() {
            if !avoid_guard.insert(bb) { continue; }
            for succ in real_succs(bb) {
                if !gblocks.contains(&succ) && !avoid_guard.contains(&succ) {
                    queue.push(succ);
                }
            }
        }
        let mut others: BTreeSet<usize> = BTreeSet::new();
        for s in &facts.switches {
            if s.branch == Some(*branch_hir) && avoid_guard.contains(&s.edge.switch.block)
                && avoid_guard.contains(&s.edge.successor)
                && real_succs(s.edge.switch.block).contains(&s.edge.successor)
            {
                if let Some(other) = s.arm.filter(|&a| a != *arm_idx) {
                    others.insert(other);
                }
            }
        }
        // (`_ => ()` has neither a test nor code of its own. A mismatch
        // that gets past every other arm's entry is on its path.)
        if let rustc_hir::Node::Expr(rustc_hir::Expr { kind: rustc_hir::ExprKind::Match(_, arms, _), span, .. }) = tcx.hir_node(*branch_hir) {
            let entry = |a: usize| facts.switches.iter().any(|s| s.branch == Some(*branch_hir) && s.arm == Some(a));
            let last = arms.len() - 1;
            if last != *arm_idx && !entry(last) {
                let entries: BTreeSet<BasicBlock> = facts.switches.iter()
                    .filter(|s| s.branch == Some(*branch_hir) && s.arm.is_some())
                    .map(|s| s.edge.successor).collect();
                let mut seen: BTreeSet<BasicBlock> = BTreeSet::new();
                let mut queue: Vec<BasicBlock> = switch_blocks.iter().copied()
                    .filter(|bb| !entries.contains(bb)).collect();
                while let Some(bb) = queue.pop() {
                    if gblocks.contains(&bb) || entries.contains(&bb) || !seen.insert(bb) { continue; }
                    let data = &body.basic_blocks[bb];
                    let outside = (0..=data.statements.len()).any(|idx| {
                        let at = body.source_info(Location { block: bb, statement_index: idx }).span.source_callsite();
                        !at.is_dummy() && !span.contains(at)
                    });
                    if outside { others.insert(last); break; }
                    queue.extend(real_succs(bb));
                }
            }
        }
        for &bb in &avoid_guard {
            let data = &body.basic_blocks[bb];
            for idx in 0..=data.statements.len() {
                let loc = Location { block: bb, statement_index: idx };
                if let Some(other) = arm_body_of(body.location_to_hir_id(loc), *branch_hir) {
                    if other != *arm_idx {
                        others.insert(other);
                    }
                }
            }
        }
        if !others.is_empty() {
            bypassed_arms.insert((branch_key.clone(), *arm_idx), others);
        }
    }
    // txfix2: the blocks of a guard's code, or the first block past it,
    // that run only once the guard turned out false: no path inside the
    // `match` from them reaches a block of the arm's body.
    let mut false_blocks: BTreeMap<(BranchId, usize), (BTreeSet<BasicBlock>, Option<String>)> = BTreeMap::new();
    for (key, (branch_hir, gblocks)) in &guard_blocks {
        // (By source span: a MIR location's lint-root HIR is coarser than
        // the arm's body, `=> 1`.)
        let rustc_hir::Node::Expr(rustc_hir::Expr { kind: rustc_hir::ExprKind::Match(_, arms, _), span: match_span, .. }) = tcx.hir_node(*branch_hir) else { continue };
        let Some(arm) = arms.get(key.1) else { continue };
        // (The arm's body's own code: an assignment or a call, not the
        // scope bookkeeping, `StorageDead`s, the guard's false edge carries
        // with the body's span too.)
        // (`=> format!(..)`: the arm's body is the macro's call as written.)
        let body_span = arm.body.span.source_callsite();
        let in_body = |span: rustc_span::Span| { let span = span.source_callsite(); !span.is_dummy() && body_span.contains(span) };
        let own: BTreeSet<BasicBlock> = body.basic_blocks.iter_enumerated()
            .filter(|(_, data)| !data.is_cleanup)
            .filter(|(_, data)| data.statements.iter().any(|st| matches!(st.kind, rustc_middle::mir::StatementKind::Assign(_)) && in_body(st.source_info.span))
                || !matches!(data.terminator().kind, TerminatorKind::Goto { .. } | TerminatorKind::FalseEdge { .. } | TerminatorKind::FalseUnwind { .. })
                    && in_body(data.terminator().source_info.span))
            .map(|(bb, _)| bb).collect();
        if own.is_empty() { continue; }
        // (A block of the `match` itself: every statement of it written
        // inside the `match`. The walk stops where control leaves it, so a
        // loop around the `match` doesn't bring the false side back to the
        // arm.)
        let in_match = |bb: BasicBlock| {
            let data = &body.basic_blocks[bb];
            (0..=data.statements.len()).all(|idx| {
                let span = body.source_info(Location { block: bb, statement_index: idx }).span.source_callsite();
                span.is_dummy() || match_span.contains(span)
            })
        };
        let reaches_arm = |start: BasicBlock| -> bool {
            let mut seen: BTreeSet<BasicBlock> = BTreeSet::new();
            let mut stack = vec![start];
            while let Some(bb) = stack.pop() {
                if own.contains(&bb) { return true; }
                if !seen.insert(bb) || !in_match(bb) { continue; }
                stack.extend(real_succs(bb));
            }
            false
        };
        let candidates: BTreeSet<BasicBlock> = gblocks.iter().copied().chain(gblocks.iter().flat_map(|&bb| real_succs(bb))).collect();
        let falses: BTreeSet<BasicBlock> = candidates.into_iter().filter(|&bb| !reaches_arm(bb)).collect();
        // (The guard's source as a code span, at most 30 characters.)
        let words = arm.guard.filter(|g| !g.span.from_expansion())
            .and_then(|g| tcx.sess.source_map().span_to_snippet(g.span).ok())
            .map(|t| crate::utils::one_line(&t)).filter(|t| t.len() <= 30 && !t.contains('`'))
            .map(|t| format!("`{t}`"));
        if !falses.is_empty() {
            false_blocks.insert(key.clone(), (falses, words));
        }
    }
    // A guard in an or-pattern can compile to several copies of one
    // call. The wildcard does not bypass a call if every normal route
    // from entry reaches one such copy. Least fixed point: successors
    // in cycles without a proven cut give no positive evidence.
    let mut forced = BTreeSet::new();
    let mut calls = BTreeMap::<_, BTreeSet<Location>>::new();
    for (&loc, arm) in &guard_arm {
        let block = &body.basic_blocks[loc.block];
        if loc.statement_index != block.statements.len()
            || !matches!(block.terminator().kind, TerminatorKind::Call { .. })
        {
            continue;
        }
        let span = body.source_info(loc).span;
        if !span.is_dummy() && !span.from_expansion() {
            calls.entry((*arm, span.lo(), span.hi())).or_default().insert(loc);
        }
    }
    for sites in calls.values().filter(|s| s.len() > 1) {
        let mut covers: BTreeSet<_> = sites.iter().map(|s| s.block).collect();
        loop {
            let prior = covers.len();
            for bb in body.basic_blocks.indices().rev() {
                if covers.contains(&bb) || body.basic_blocks[bb].is_cleanup {
                    continue;
                }
                let next = real_succs(bb);
                if !next.is_empty() && next.iter().all(|b| covers.contains(b)) {
                    covers.insert(bb);
                }
            }
            if covers.len() == prior { break; }
        }
        if covers.contains(&rustc_middle::mir::START_BLOCK) {
            forced.extend(sites.iter().copied());
        }
    }
    (guard_arm, bypassed_arms, false_blocks, forced)
}

/// A body's model and the renderer's inputs beside it, built once the walk
/// has registered the body's columns (`shared`: the columns that draw
/// several MIR locals, which the model binds exactly).
#[allow(clippy::too_many_arguments)]
pub(crate) fn single_body<'tcx>(
    tcx: rustc_middle::ty::TyCtxt<'tcx>,
    body: &rustc_middle::mir::Body<'tcx>,
    bwf: &rustc_borrowck::consumers::BodyWithBorrowckFacts<'tcx>,
    facts: &crate::facts::BodyFacts,
    table: &StateTable,
    def_id: rustc_span::def_id::LocalDefId,
    fn_line: usize,
    shared: &[(String, Vec<PlaceId>)],
) -> SingleBody {
    let function = FunctionStart { body: def_id.to_def_id(), line: fn_line };
    let model = BodyModel::build(tcx, body, bwf, facts, table, function, shared);
    let running = crate::facts::draw_model::running_successors(body);
    let (guard_arm, _, _, _) = guard_arm_info(tcx, body, facts);
    let later_tests = facts.switches.iter().filter_map(|s| {
        let (branch, arm) = (s.branch?, s.arm?);
        // (A `while`'s condition belongs to its loop.)
        let is_if = matches!(tcx.hir_node(branch), rustc_hir::Node::Expr(e) if matches!(e.kind,
            rustc_hir::ExprKind::If(..) | rustc_hir::ExprKind::Loop(_, _, rustc_hir::LoopSource::While, _)));
        let is_guard = guard_arm.get(&s.edge.switch).is_some_and(|k| *k != (crate::facts::draw_model::branch_key(branch), arm));
        let first = !facts.switches.iter().any(|o| o.branch == Some(branch) && o.edge.switch != s.edge.switch
            && body.basic_blocks.dominators().dominates(o.edge.switch.block, s.edge.switch.block));
        ((is_if || is_guard) && !first).then_some((crate::facts::draw_model::branch_key(branch), arm, s.edge.switch))
    }).collect::<Vec<_>>();
    let mut last_test_rows: BTreeMap<(BranchId, usize), (usize, Location)> = BTreeMap::new();
    for s in &facts.switches {
        let (Some(branch), Some(arm)) = (s.branch, s.arm) else { continue };
        let (key, at) = (crate::facts::draw_model::branch_key(branch), s.edge.switch);
        let row = tcx.end_row_of(body.source_info(at).span.source_callsite()).0;
        if row <= tcx.row_of(tcx.hir_span(branch)).0 || !later_tests.contains(&(key, arm, at)) || guard_arm.contains_key(&at) { continue; }
        let last = last_test_rows.entry((key, arm)).or_insert((row, at));
        *last = (*last).max((row, at));
    }
    let required = facts.required_arms(body);
    let mut out = SingleBody {
        graph: Default::default(),
        selection: crate::facts::selection::Selection::collect(tcx, body),
        fn_line,
        closing_line: tcx.end_row_of(tcx.hir_body_owned_by(def_id).value.span).0,
        function,
        required_arms: required.iter()
            .map(|(&bb, path)| (bb, crate::facts::draw_model::leg_label(path))).collect(),
        closure_frame: None,
        static_uses: static_uses(tcx, body),
        vec_elements: BTreeSet::new(),
        constant_returns: BTreeSet::new(),
        static_references: BTreeSet::new(),
        scope_end_sites: {
            use rustc_middle::mir::{Location, StatementKind, TerminatorKind};
            let mut sites: BTreeMap<rustc_middle::mir::Local, BTreeSet<Location>> = BTreeMap::new();
            for &bb in running.keys() {
                let data = &body.basic_blocks[bb];
                for (statement_index, st) in data.statements.iter().enumerate() {
                    if let StatementKind::StorageDead(local) = st.kind {
                        sites.entry(local).or_default().insert(Location { block: bb, statement_index });
                    }
                }
                match &data.terminator().kind {
                    TerminatorKind::Drop { place, .. } => { sites.entry(place.local).or_default().insert(body.terminator_loc(bb)); }
                    TerminatorKind::Return => for local in body.args_iter() { sites.entry(local).or_default().insert(body.terminator_loc(bb)); },
                    _ => {}
                }
            }
            sites
        },
        storage_starts: {
            let mut starts: BTreeMap<rustc_middle::mir::Local, BTreeSet<rustc_middle::mir::Location>> = BTreeMap::new();
            for &bb in running.keys() {
                for (statement_index, st) in body.basic_blocks[bb].statements.iter().enumerate() {
                    if let rustc_middle::mir::StatementKind::StorageLive(local) = st.kind {
                        starts.entry(local).or_default().insert(rustc_middle::mir::Location { block: bb, statement_index });
                    }
                }
            }
            starts
        },
        is_fn: { use rustc_hir::def::DefKind; matches!(tcx.def_kind(def_id), DefKind::Fn | DefKind::AssocFn | DefKind::Closure) },
        gives: running.keys().filter(|&&bb| !body.basic_blocks[bb].is_cleanup && !body.return_ty().is_unit()).flat_map(|&bb| {
            body.basic_blocks[bb].statements.iter().enumerate().filter(|(_, s)| matches!(&s.kind, rustc_middle::mir::StatementKind::Assign(a) if a.0.as_local() == Some(rustc_middle::mir::RETURN_PLACE)))
                .map(move |(i, _)| Location { block: bb, statement_index: i })
        }).collect(),
        returns: running.keys().any(|&bb| matches!(body.basic_blocks[bb].terminator().kind, rustc_middle::mir::TerminatorKind::Return)),
        running,
        model,
    };
    (out.vec_elements, out.constant_returns, out.static_references) = returned_parts(tcx, body, &out.model.transfers);
    out
}

/// Task A: the model identities a painted mark stands for (written as
/// `rv_attrs::IDENTITY_ATTRS`): its sites in the body's arena, the fact
/// effects and loans it states, and, for a clause with no site of its own,
/// where the clause comes from (`origins`: a syntax-only annotation, a
/// release note on the lender). Nothing is filled in from a nearby mark.
#[derive(Default, Clone, Debug)]
struct MarkIdentity {
    sites: Vec<SiteId>,
    effects: Vec<EffectId>,
    loans: BTreeSet<usize>,
    origins: Vec<&'static str>,
}

impl MarkIdentity {
    fn site(&mut self, site: SiteId) {
        if !self.sites.contains(&site) { self.sites.push(site); }
    }

    fn effect(&mut self, token: EffectId) {
        if !self.effects.contains(&token) { self.effects.push(token); }
    }

    fn origin(&mut self, origin: &'static str) {
        if !self.origins.contains(&origin) { self.origins.push(origin); }
    }

    fn extend(&mut self, other: &MarkIdentity) {
        for s in &other.sites { self.site(*s); }
        for e in &other.effects { self.effect(e.clone()); }
        self.loans.extend(other.loans.iter().copied());
        for o in &other.origins { self.origin(o); }
    }

    /// The same, as its element carries it.
    fn identity(&self, body: u32) -> Identity {
        let mut i = Identity::default();
        i.sites = self.sites.iter().map(|s| (body, *s)).collect();
        i.effects.clone_from(&self.effects);
        i.loans = self.loans.iter().copied().collect();
        i.origins = self.origins.iter().map(|o| rv_attrs::Origin::Named(o)).collect();
        i
    }
}

impl SingleBody {
}

#[derive(Default)]
struct ModelArrows {
    /// Each with its row; where its ends stand (by its id and the column); and
    /// their height, where that isn't the row's.
    events: Vec<(usize, crate::svg_generator::data::GivenArrow)>,
    ends: BTreeMap<(usize, u64), i64>,
    end_ys: BTreeMap<(usize, u64), i64>,
    /// What each stands for.
    identities: BTreeMap<usize, Identity>,
    /// Where something is handed to the caller, and the rows it leaves on.
    to_caller: BTreeSet<(rustc_hir::def_id::DefIndex, Location)>,
    caller_rows: BTreeSet<(rustc_hir::def_id::DefIndex, usize)>,
}

/// Task E: each painted dot's position under every site it stands for,
/// by body and column: its x, its y, the y of its row, and how the dot
/// stands for the site (`tier`): 0, one of its sites or a phase of the same
/// instruction (`FlowRole::Within`); 1, an observation `Derived` from one
/// (a loop exit's copy); 2, the place's site of a fact effect its clauses
/// state (a loan end merged into a holder's dot). An endpoint is the dot
/// of the lowest tier.
// One compiler place can be drawn in more than one registered column.
// Keep the registration as well as the compiler identity so their anchors
// stay separate even when their places or display labels coincide.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct DotColumn(PlaceIx, u64);

/// The dots a point of the MIR does something at, per column.
type Doers = BTreeMap<(rustc_hir::def_id::DefIndex, DotColumn), Vec<(rustc_middle::mir::Location, i64, i64, Does)>>;

/// What an instruction does to the column on whose dot it is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Does { Something, Gets, GetsBack }

type SiteDots = BTreeMap<(rustc_hir::def_id::DefIndex, DotColumn), ColumnDots>;

/// A column's dots under the sites they stand for. All sites at one
/// instruction have the same ones.
struct ColumnDots {
    at: BTreeMap<rustc_middle::mir::Location, Vec<(i64, i64, i64, u8)>>,
    /// The painted sites at which an effect happens.
    acting: Vec<SiteId>,
}
impl ColumnDots {
}

/// The MIR instruction a site observes or acts at.
fn site_location(model: &BodyModel, site: SiteId) -> Option<rustc_middle::mir::Location> {
    match &model.sites.get(site).origin {
        SiteOrigin::Effect { effect, .. } => Some(model.effect_ids[effect.0 as usize].0.occurrence.at),
        SiteOrigin::Mir { point: SegmentPoint::Before(at) | SegmentPoint::After(at) | SegmentPoint::Edge { from: at, .. }, .. } => Some(*at),
        _ => None,
    }
}

/// Compiler places already assigned by column registration. Holder consumers
/// receive these places; display labels never become loan identities.
pub(super) fn registered_places(vd: &VisualizationData, def: rustc_hir::def_id::DefId, rap: &ResourceAccessPoint) -> Vec<PlaceId> {
    let _ = def; // The column hash is already registered within this compiler body.
    vd.column_places.get(rap.hash()).cloned().unwrap_or_default()
}

/// The dot events after which a column holds nothing more to state (the
/// invariant checker's `END`, `PASS_END` and temporary drops).
const COLUMN_ENDS: &[&str] = &[
    "move", "owner_go_out_of_scope", "ref_go_out_of_scope", "manually_drop_by_hand", "loop_exit_move", "or_alt_move",
    "closure_call", "loop_iterator_drop", "owner_drop_unless_returned", "loop_end", "tuple_temp_drop", "temporary_drop", "dead_else_note",
];

/// A dot collected while the columns are drawn, painted after them.
#[derive(Clone)]
struct SingleDot {
    /// The body and the place (its MIR locals) the dot is of: the
    /// model's identity, not a first line or a name.
    body: rustc_hir::def_id::DefIndex,
    locals: BTreeSet<rustc_middle::mir::Local>,
    /// The MIR locations of the effects it states (`DotEntry::at`).
    at: BTreeSet<rustc_middle::mir::Location>,
    hash: u64,
    x: i64,
    y: i64,
    owner_key: i64,
    is_member: bool,
    var: String,
    row: usize,
    events: Vec<&'static str>,
    drop: Falls,
    /// Its row is in a region that never runs (N2): it describes the
    /// checked path only.
    dead: bool,
    /// Task A: what the dot stands for (`MarkIdentity`).
    identity: MarkIdentity,
    /// The mark it draws, where the lines come from the graph.
    mark: Option<crate::facts::marks::Mark>,
}

// The SVG pass coalesces coincident copies of a mark. A neighbour's
// explanatory clause must reach each copy or their titles would diverge.
/// agg2 (D82.2): what the code does to each `static` it uses, from MIR:
/// a place reached through the static's address (rustc's static identity,
/// `check_static_ptr`) is read (copied), written (with the old value's
/// drop, a `Drop` of it), or borrowed (into a binding, or passed to a
/// call), and a static's address passed to a call is a shared borrow of
/// it. Statics have no lifetime column.
#[derive(Debug, Clone)]
struct StaticUse {
    row: usize,
    item: rustc_hir::def_id::DefId,
    name: String,
    holder: Option<rustc_middle::mir::Local>,
}

fn static_uses<'tcx>(tcx: rustc_middle::ty::TyCtxt<'tcx>, body: &rustc_middle::mir::Body<'tcx>) -> Vec<StaticUse> {
    use rustc_middle::mir::{Local, Operand, Place, ProjectionElem, Rvalue, StatementKind, TerminatorKind};
    // (The static a local holds the address of: `_2 = const {alloc: &T}`.)
    let address = |local: Local| -> Option<rustc_hir::def_id::DefId> {
        body.basic_blocks.iter().flat_map(|d| &d.statements).find_map(|st| match &st.kind {
            StatementKind::Assign(a) if a.0.as_local() == Some(local) => match &a.1 {
                Rvalue::Use(Operand::Constant(c)) => c.check_static_ptr(tcx),
                _ => None,
            },
            _ => None,
        })
    };
    let through = |place: &Place<'tcx>| (place.projection.first() == Some(&ProjectionElem::Deref)).then(|| address(place.local)).flatten();
    let line = |span: rustc_span::Span| tcx.row_of(span.source_callsite()).0;
    let user = |local: Local| body.local_decls[local].is_user_variable();
    let named = |local: Local| body.var_debug_info.iter()
        .any(|v| matches!(v.value, rustc_middle::mir::VarDebugInfoContents::Place(p) if p.as_local() == Some(local)));
    // (Whether a temporary is passed to a call the student wrote.)
    let passed = |local: Local| body.basic_blocks.iter().any(|d| match &d.terminator().kind {
        TerminatorKind::Call { func, args, fn_span, .. } if !fn_span.from_expansion()
            && args.iter().any(|a| a.node.place().is_some_and(|p| p.local == local && p.projection.is_empty())) =>
            crate::facts::draw_model::callee_name(tcx, func, *fn_span).is_some(),
        _ => false,
    });
    // (The binding a temporary reference goes on into, `r = &mut (*_3)`.)
    let holder_of = |local: Local| body.basic_blocks.iter().flat_map(|d| &d.statements).find_map(|st| match &st.kind {
        StatementKind::Assign(a) if user(a.0.local) && a.0.projection.is_empty() => match &a.1 {
            Rvalue::Ref(_, _, p) if p.local == local && p.projection.as_slice() == [ProjectionElem::Deref] => Some(a.0.local),
            Rvalue::Use(Operand::Copy(p) | Operand::Move(p)) if p.as_local() == Some(local) => Some(a.0.local),
            _ => None,
        },
        _ => None,
    });
    let mut out: Vec<StaticUse> = Vec::new();
    let mut push = |row: usize, item: rustc_hir::def_id::DefId, holder: Option<Local>| out.push(StaticUse { row, item, name: tcx.item_name(item).to_string(), holder });
    for data in body.basic_blocks.iter() {
        for st in &data.statements {
            let StatementKind::Assign(a) = &st.kind else { continue };
            if st.source_info.span.from_expansion() { continue; }
            let row = line(st.source_info.span);
            let mut reads: Vec<&Place<'tcx>> = Vec::new();
            match &a.1 {
                Rvalue::Use(Operand::Copy(p)) | Rvalue::CopyForDeref(p) => reads.push(p),
                Rvalue::BinaryOp(_, ops) => for op in [&ops.0, &ops.1] { if let Operand::Copy(p) = op { reads.push(p); } },
                Rvalue::UnaryOp(_, Operand::Copy(p)) | Rvalue::Cast(_, Operand::Copy(p), _) => reads.push(p),
                Rvalue::Ref(_, _, p) => if let Some(def) = through(p) {
                    let held = if user(a.0.local) && a.0.projection.is_empty() { Some(a.0.local) } else { holder_of(a.0.local) };
                    if let Some(local) = held.filter(|&l| named(l)) { push(row, def, Some(local)); }
                    else if passed(a.0.local) { push(row, def, None); }
                },
                _ => {}
            }
            // (A copy into a binding, `let n = COUNT;`, is said on its dot.)
            for p in reads.into_iter().filter(|_| !(user(a.0.local) && a.0.projection.is_empty())) {
                if let Some(def) = through(p) { push(row, def, None); }
            }
            if let Some(def) = through(&a.0) { push(row, def, None); }
        }
        match &data.terminator().kind {
            // (A static's own address passed to a call, `HITS.fetch_add(..)`:
            // a shared borrow of it.)
            TerminatorKind::Call { func, args, fn_span, .. } if !fn_span.from_expansion() => {
                for arg in args {
                    let Some(p) = arg.node.place().filter(|p| p.projection.is_empty()) else { continue };
                    let Some(def) = address(p.local).filter(|def| !tcx.is_mutable_static(*def)) else { continue };
                    if crate::facts::draw_model::callee_name(tcx, func, *fn_span).is_some() { push(line(*fn_span), def, None); }
                }
            }
            // (A `Drop` ends its block: the write it replaces opens the next.)
            TerminatorKind::Drop { place, target, .. } => if let Some(def) = through(place) {
                for st in &body.basic_blocks[*target].statements {
                    if matches!(&st.kind, StatementKind::Assign(a) if through(&a.0) == Some(def)) { push(line(st.source_info.span), def, None); }
                }
            },
            _ => {}
        }
    }
    out
}

/// Each column's room left and right of its line, in branch-weight
/// units (`layout::extent` of its place's lane tree), for
/// `compute_column_layout`: the tree `SiteLayout` places the lanes with,
/// so the reserved width and the drawn lanes can't drift.
pub(super) fn column_extents(bodies: &[SingleBody]) -> BTreeMap<u64, (i64, i64)> {
    bodies.iter().flat_map(|b| &b.graph.columns).map(|c| (c.drawn.hash, (0, c.drawn.lanes.max(1) as i64 - 1))).collect()
}

/// Preserve display labels in ordinary figures. Where two registered
/// columns anywhere in a figure have the same label, serialize their compiler places
/// separately; a scope marker is presentation metadata, not an identity.
pub(super) fn column_identities(vd: &VisualizationData, bodies: &[SingleBody]) -> BTreeMap<u64, String> {
        let mut labels: BTreeMap<String, Vec<(u64, rustc_hir::def_id::DefId, String)>> = BTreeMap::new();
        for (&hash, timeline) in &vd.timelines {
            let Some(start) = vd.fn_source_lines.get(&hash) else { continue };
            let Some(body) = bodies.iter().find(|body| body.function.body == start.body) else { continue };
            let rap = &timeline.resource_access_point;
            if rap.is_fn() { continue; }
            let static_def = match rap { ResourceAccessPoint::Owner(owner) => owner.static_def, _ => None };
            let key = if let Some(def) = static_def {
                format!("static{}:{}", def.krate.as_u32(), def.index.as_u32())
            } else {
                let ids = body.model.column_place(vd.column_places.get(&hash).map_or(&[], Vec::as_slice), vd.synthetic_places.get(&hash))
                    .map(|(place, _)| body.model.sites.places[place.place_ix.0 as usize].typed.clone())
                    .unwrap_or_else(|| registered_places(vd, start.body, rap));
                if ids.is_empty() { continue; }
                serde_json::to_string(&ids).unwrap()
            };
            labels.entry(crate::expr_visitor_utils::display_text(rap.name())).or_default().push((hash, start.body, key));
        }
        let mut ids: BTreeMap<u64, String> = labels.into_iter().filter(|(_, columns)| columns.len() > 1).flat_map(|(name, mut columns)| {
            columns.sort_by_key(|(hash, body, places)| (body.krate.as_u32(), body.index.as_u32(), places.clone(), *hash));
            // Compact presentation IDs keep the compiler identity in the
            // registration, without embedding JSON delimiters in SVG IDs.
            columns.into_iter().enumerate().map(move |(index, (hash, body, _))|
                (hash, format!("{name}@b{}_p{index}", body.index.as_u32())))
        }).collect();
        // Preserve the readable field hierarchy in serialization. The
        // parent is selected by compiler-place containment, never by the
        // field's spelling; the suffix below is presentation only.
        let mut registered: Vec<_> = vd.timelines.iter().filter_map(|(&hash, timeline)| {
            let body = vd.fn_source_lines.get(&hash)?.body;
            let places = registered_places(vd, body, &timeline.resource_access_point);
            let depth = places.iter().map(|p| p.projection.len()).min()?;
            Some((depth, hash, body, places, crate::expr_visitor_utils::display_text(timeline.resource_access_point.name())))
        }).collect();
        registered.sort_by_key(|(depth, hash, ..)| (*depth, *hash));
        for (depth, hash, body, places, name) in &registered {
            let parent = registered.iter().filter(|(d, _, b, parents, _)| d < depth && b == body
                && places.iter().all(|p| parents.iter().any(|parent| parent.contains(p))))
                .max_by_key(|(d, ..)| d);
            let Some((_, parent_hash, _, _, parent_name)) = parent else { continue };
            let Some(parent_id) = ids.get(parent_hash) else { continue };
            if let Some(suffix) = name.strip_prefix(parent_name).filter(|suffix| suffix.starts_with('.')) {
                ids.insert(*hash, format!("{parent_id}{suffix}"));
            }
        }
        ids
}

/// lfF: the columns the single renderer draws nothing for because the
/// model has no place for them (a `static` the facts don't name, D40.3/D34:
/// `let g = GREETING;` states the static on g's own mark). They get no
/// layout slot and no header: a label over an empty column reads as a
/// variable that exists and does nothing.
pub(super) fn placeless_columns(vd: &VisualizationData, bodies: &[SingleBody]) -> BTreeSet<u64> {
        let drawn: BTreeSet<u64> = bodies.iter().flat_map(|b| &b.graph.columns).filter(|c| !c.drawn.pieces.is_empty() || !c.drawn.dots.is_empty()).map(|c| c.drawn.hash).collect();
        vd.timelines.iter().filter(|(h, t)| !t.resource_access_point.is_fn() && !drawn.contains(h)).map(|(h, _)| *h).collect()
}

/// The model's drawn arrows and dot positions from a side-effect-free pre-pass,
/// used by `timeline_panel::plan_arrow_stack_rows` to compute exact blank-row
/// insertions without running `untangle` or Handlebars rendering.
pub(super) struct PlannedArrows {
    pub(super) events: Vec<(usize, crate::svg_generator::data::GivenArrow)>,
    pub(super) ends: BTreeMap<(usize, u64), i64>,
    pub(super) end_ys: BTreeMap<(usize, u64), i64>,
    pub(super) dots: Vec<(u64, i64, i64, usize)>,
    /// Where a triangle says that a value is dropped.
    pub(super) drops: BTreeSet<(i64, i64)>,
    /// The columns' own lines.
    pub(super) strokes: Vec<((f64, f64), (f64, f64))>,
}

/// Plans the model's drawn arrows and dot positions on the current provisional
/// `vd.rows`, with no SVG output.
pub(super) fn plan_arrows(
    vd: &VisualizationData,
    layout: &BTreeMap<u64, TimelineColumnData>,
    rctx: &mut RenderCtx,
) -> Option<PlannedArrows> {
    if vd.rows.is_none() {
        return None;
    }
    let mut dummy_output = BTreeMap::new();
    let dummy_registry = Handlebars::new();
    let mut planned = None;
    let bodies = std::rc::Rc::clone(&rctx.bodies);
    render_with(&bodies, &mut dummy_output, vd, layout, &dummy_registry, 0, Some(&mut planned), rctx);
    planned
}

/// Renders every column from its model. Returns `(lowest painted y, updated width)`.
pub(super) fn render(
    output: &mut BTreeMap<i64, (TimelinePanelData, TimelinePanelData)>,
    vd: &VisualizationData,
    layout: &BTreeMap<u64, TimelineColumnData>,
    registry: &Handlebars,
    width: i32,
    rctx: &mut RenderCtx,
) -> (i64, i32) {
    let bodies = std::rc::Rc::clone(&rctx.bodies);
    render_with(&bodies, output, vd, layout, registry, width, None, rctx)
}

#[allow(clippy::too_many_arguments)]
fn render_with(
    bodies: &[SingleBody],
    output: &mut BTreeMap<i64, (TimelinePanelData, TimelinePanelData)>,
    vd: &VisualizationData,
    layout: &BTreeMap<u64, TimelineColumnData>,
    registry: &Handlebars,
    width: i32,
    plan_out: Option<&mut Option<PlannedArrows>>,
    rctx: &mut RenderCtx,
) -> (i64, i32) {
    render::render_with(bodies, output, vd, layout, registry, width, plan_out, rctx)
}

/// A place reached through a static's address: `*_2` with `_2 = const
/// {alloc: &T}`, also through the reborrows and copies MIR stages it in
/// (rustc's static identity, `check_static_ptr`).
fn through_static<'a, 'tcx>(tcx: rustc_middle::ty::TyCtxt<'tcx>, place: rustc_middle::mir::Place<'tcx>,
    assigned: &dyn Fn(rustc_middle::mir::Local) -> Option<&'a rustc_middle::mir::Rvalue<'tcx>>, depth: usize) -> Option<rustc_hir::def_id::DefId> {
    use rustc_middle::mir::{Operand, Rvalue};
    if depth > 8 || place.projection.first() != Some(&rustc_middle::mir::ProjectionElem::Deref) { return None; }
    match assigned(place.local) {
        Some(Rvalue::Use(Operand::Constant(c))) => c.check_static_ptr(tcx),
        Some(Rvalue::Ref(_, _, p)) => through_static(tcx, *p, assigned, depth + 1),
        Some(Rvalue::Use(Operand::Copy(p) | Operand::Move(p)) | Rvalue::Cast(_, Operand::Copy(p) | Operand::Move(p), _)) if p.projection.is_empty() =>
            through_static(tcx, tcx.mk_place_deref(*p), assigned, depth + 1),
        _ => None,
    }
}

/// agg3 (D83): the static a reference made or passed on by `rvalue`
/// points into (`&PRIMES`, `&ORIGIN.x`, the `&[i32]` cast of `&PRIMES`).
fn static_reference_read<'a, 'tcx>(tcx: rustc_middle::ty::TyCtxt<'tcx>, rvalue: &rustc_middle::mir::Rvalue<'tcx>,
    assigned: &dyn Fn(rustc_middle::mir::Local) -> Option<&'a rustc_middle::mir::Rvalue<'tcx>>) -> Option<rustc_hir::def_id::DefId> {
    use rustc_middle::mir::{Operand, Rvalue};
    match rvalue {
        Rvalue::Ref(_, _, p) => through_static(tcx, *p, assigned, 0),
        Rvalue::Use(Operand::Copy(p) | Operand::Move(p)) | Rvalue::Cast(_, Operand::Copy(p) | Operand::Move(p), _) if p.projection.is_empty() =>
            through_static(tcx, tcx.mk_place_deref(*p), assigned, 0),
        _ => None,
    }
}

/// D58.4: the transfers into an element of the `Vec` a returned `vec!`
/// creates (`SingleBody::vec_elements`), the returned constants
/// (`SingleBody::constant_returns`) and the references to a `static`
/// (`SingleBody::static_references`), by index in the model's transfers:
/// from the producing call's callee, the operand MIR reads, and the
/// static's address that reference is taken through (rustc's static
/// identity, `check_static_ptr`).
fn returned_parts<'tcx>(tcx: rustc_middle::ty::TyCtxt<'tcx>, body: &rustc_middle::mir::Body<'tcx>,
    transfers: &[crate::facts::draw_model::transfers::Transfer]) -> (BTreeSet<usize>, BTreeSet<usize>, BTreeSet<usize>) {
    use rustc_middle::mir::{Local, Operand, Rvalue, StatementKind, TerminatorKind, RETURN_PLACE};
    let assigned = |local: Local| body.basic_blocks.iter().flat_map(|data| &data.statements).find_map(|st| match &st.kind {
        StatementKind::Assign(a) if a.0.as_local() == Some(local) => Some(&a.1), _ => None,
    });
    let reads_static = |t: &crate::facts::draw_model::transfers::Transfer| body[t.at.block].statements.get(t.at.statement_index).is_some_and(|s| match &s.kind {
        StatementKind::Assign(a) => match &a.1 {
            // (A field of a returned aggregate: the operand it reads.)
            Rvalue::Aggregate(_, ops) => t.proof.operand.and_then(|o| ops.get(rustc_abi::FieldIdx::from_usize(o)))
                .and_then(Operand::place).is_some_and(|p| p.projection.is_empty() && through_static(tcx, tcx.mk_place_deref(p), &assigned, 0).is_some()),
            rvalue => static_reference_read(tcx, rvalue, &assigned).is_some(),
        },
        _ => false,
    });
    let mut statics = BTreeSet::new();
    let into_vec = |at: &Location| *at == body.terminator_loc(at.block)
        && matches!(&body[at.block].terminator().kind, TerminatorKind::Call { func, .. }
            if func.const_fn_def().is_some_and(|(def, _)| tcx.is_diagnostic_item(rustc_span::Symbol::intern("box_assume_init_into_vec_unsafe"), def)));
    let (mut elements, mut constants) = (BTreeSet::new(), BTreeSet::new());
    for (i, t) in transfers.iter().enumerate() {
        if t.local == RETURN_PLACE && !t.returned && matches!(t.how, "move" | "copy") && t.producer.as_ref().is_some_and(into_vec) {
            elements.insert(i);
        }
        if t.returned {
            let read = body[t.at.block].statements.get(t.at.statement_index).and_then(|s| match &s.kind {
                StatementKind::Assign(a) => match &a.1 {
                    Rvalue::Use(op) => Some(op),
                    Rvalue::Aggregate(_, ops) => t.proof.operand.and_then(|o| ops.get(rustc_abi::FieldIdx::from_usize(o))),
                    _ => None,
                },
                _ => None,
            });
            if matches!(read, Some(Operand::Constant(_))) { constants.insert(i); }
        }
        if t.reference && reads_static(t) { statics.insert(i); }
    }
    (elements, constants, statics)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_body(index: u32, name: &str) -> crate::facts::effects::BodyId {
        use rustc_hir::def_id::{DefId, DefIndex, LOCAL_CRATE};
        crate::facts::effects::BodyId::new(DefId { krate: LOCAL_CRATE, index: DefIndex::from_u32(index) }, name.to_owned())
    }

    #[test]
    fn body_identity_does_not_depend_on_its_diagnostic_label() {
        assert_eq!(test_body(1, "first"), test_body(1, "renamed"));
        assert_ne!(test_body(1, "value"), test_body(2, "value"));
    }

    #[test]
    fn mark_effects_retain_body_identity() {
        // identity_figure_columns.rs has independent moves of _1 in two
        // bodies. Attribute tokens are body-relative; they cannot be used
        // as the identity of an effect before serialization.
        let effect = |index: u32, name: &str| EffectId {
            body: test_body(index, name),
            occurrence: crate::facts::Occurrence { at: Location::START, exit: None, successor: None },
            slot: crate::facts::effects::EffectSlot::Place(PlaceId {
                local: rustc_middle::mir::Local::from_usize(1), projection: Vec::new(),
            }),
            role: crate::facts::effects::EffectKind::Move,
        };
        let (first, second) = (effect(1, "first"), effect(2, "second"));
        let mut a = MarkIdentity::default();
        a.effect(first.clone());
        let mut b = MarkIdentity::default();
        b.effect(second.clone());
        a.extend(&b);
        a.extend(&b);
        assert_eq!(a.effects, vec![first, second]);
    }
}
