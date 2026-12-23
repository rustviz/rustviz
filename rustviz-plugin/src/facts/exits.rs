//! geo6 (b): exit points that own their tails, and the routes the samples
//! run on (D47: an exit's tail, its drops and storage ends, is drawn on
//! the route it departs from, at the row where it departs).
//!
//! An exit's departure is where its path leaves the code written before
//! it: the edge out of the exit's own MIR (a `break` value's store,
//! `return`'s `_0 = …`, a `?`'s residual arm), or, for an exit with no MIR
//! of its own (a `continue`, a `break` of a unit loop), the edges out of
//! the arm it is written in that don't lead to that arm's join. Its tail
//! is what runs from there to its target: the loop's head (`continue`),
//! the first location past the loop or block it leaves (`break`), the
//! `return` (`return`, `?`). Nothing here reads a row: the routes are MIR
//! paths, and their rows come from the row plan (`exec::DrawnRows`).

use crate::row_space::RowOf;
use super::legs::Sample;
use super::schema::{point_locations, SegmentPoint};
use super::SourceArm;
use super::exec::{location_successors, ExecOrder};
use super::loops::LoopSpan;
use serde::Serialize;
use rustc_hir::HirId;
use rustc_middle::mir::{BasicBlock, Body, Location, StatementKind, TerminatorKind};
use rustc_middle::ty::TyCtxt;
use rustc_utils::BodyExt;
use std::collections::{BTreeMap, BTreeSet};

/// How control leaves a scope (a written exit, `hir_exits`; geo6: a call
/// that never returns, `exits::ExitPoint`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub(crate) enum ExitKind { Break, Continue, Return, Try, Diverge }

/// A written exit: its HIR id and row, the loop or block a `break` or
/// `continue` leaves, and the innermost decided arm it is written in.
#[derive(Clone, Copy, Debug)]
pub(crate) struct HirExit {
    pub hir: rustc_hir::HirId,
    pub site: rustc_span::Span,
    pub kind: ExitKind,
    pub row: usize,
    /// Where it is written (line, 1-based column of its start), as the
    /// fact layer's exit sites are located (`single::exit_positions`).
    pub at: (usize, usize),
    pub target: Option<rustc_hir::HirId>,
    pub arm: Option<SourceArm>,
}

pub(crate) fn hir_exits(tcx: TyCtxt<'_>, def_id: rustc_span::def_id::LocalDefId, decided: &[rustc_hir::HirId]) -> Vec<HirExit> {
    struct V<'a, 'tcx> { tcx: TyCtxt<'tcx>, decided: &'a [rustc_hir::HirId], out: Vec<HirExit> }
    impl<'tcx> rustc_hir::intravisit::Visitor<'tcx> for V<'_, 'tcx> {
        fn visit_expr(&mut self, e: &'tcx rustc_hir::Expr<'tcx>) {
            use rustc_hir::ExprKind;
            let exit = match e.kind {
                ExprKind::Break(dest, _) => Some((ExitKind::Break, dest.target_id.ok())),
                ExprKind::Continue(dest) => Some((ExitKind::Continue, dest.target_id.ok())),
                // (not the `return` a `?` desugars to: that exit is the `?`'s)
                ExprKind::Ret(_) if e.span.desugaring_kind().is_none() => Some((ExitKind::Return, None)),
                ExprKind::Match(_, _, rustc_hir::MatchSource::TryDesugar(_)) => Some((ExitKind::Try, None)),
                _ => None,
            };
            // (Only exits the student wrote: not the `break` a `while` or
            // `for` loop's head desugars to.)
            if let Some((kind, target)) = exit.filter(|_| kind_written(e)) {
                let (line, col) = self.tcx.start_of(e.span.source_callsite());
                // (A `return` or `break` with a value leaves once its value
                // is evaluated: `return loop { break b; };` runs the loop's
                // rows first, so its path departs on the value's last row,
                // never above where the keyword is written.)
                let operand = match e.kind {
                    ExprKind::Ret(Some(v)) | ExprKind::Break(_, Some(v)) if !v.span.from_expansion() && !e.span.from_expansion() => Some(v.span),
                    _ => None,
                };
                let row = operand.map_or(line.0, |v| line.0.max(self.tcx.end_row_of(v).0));
                let arm = super::control::enclosing_arms(self.tcx, e.hir_id, false).into_iter().find(|a| self.decided.contains(&a.branch));
                self.out.push(HirExit { hir: e.hir_id, site: e.span.source_callsite().with_parent(None), kind, row, at: (line.0, col), target, arm });
            }
            rustc_hir::intravisit::walk_expr(self, e);
        }
    }
    fn kind_written(e: &rustc_hir::Expr<'_>) -> bool {
        matches!(e.kind, rustc_hir::ExprKind::Match(..)) || !e.span.from_expansion()
    }
    let mut v = V { tcx, decided, out: Vec::new() };
    rustc_hir::intravisit::Visitor::visit_body(&mut v, tcx.hir_body_owned_by(def_id));
    v.out
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct ExitId(pub u16);

/// Where an exit's path goes: a loop's head (by index into
/// `Routes::loops`), past a loop or a labelled (or `try`) block, out of
/// the function, or nowhere (a call that never returns).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ExitTarget { LoopHead(usize), LoopExit(usize), BlockEnd(HirId), Return, Diverge }

/// geo6 (b): one way out of a scope.
#[derive(Clone, Debug)]
pub(crate) struct ExitPoint {
    pub id: ExitId,
    pub kind: ExitKind,
    /// The written exit (`HirExit`), or the diverging call's expression.
    pub hir: Option<HirId>,
    /// Where it is written (line, 1-based column).
    pub written: (usize, usize),
    /// The full arm path it departs from (loop arms included), outer first.
    pub route: Vec<SourceArm>,
    /// Its own MIR: a value's store, a `return`'s `_0 = …`, a `?`'s
    /// residual arm (none for a `continue`).
    pub own: BTreeSet<Location>,
    /// The edges (from, to) its path leaves the code before it by: `to` is
    /// the first location only its path runs.
    pub departure: Vec<(Location, Location)>,
    /// The samples its departure is drawn at (its own code's, or the
    /// arm entry it leaves by): its row is theirs (`ExitPoint::row`).
    pub departure_samples: Vec<usize>,
    /// The row it departs on, once the row plan has placed its departure
    /// (`DrawnRows`; the written row until then).
    pub row: usize,
    /// What runs between the departure and the target.
    pub tail: BTreeSet<Location>,
    /// Where the tail stops: the target's first location (none for a
    /// `return`, or a `continue`'s head, which is not past anything).
    pub stops: BTreeSet<Location>,
    pub target: ExitTarget,
    /// The tail met code that is not a scope's end before its target
    /// (counted: the exit's path was not found).
    pub stopped_at_code: bool,
}

/// One observation the place loop consumes: a sample on one route that
/// runs it (on an exit's tail, that exit's; else the sample's own path).
#[derive(Clone, Debug)]
pub(crate) struct RoutedSample {
    pub sample: usize,
    pub route: Vec<SourceArm>,
    pub exit: Option<ExitId>,
}

/// Where a branch stands among a body's: before those written inside it and
/// those after it, `let n = f()?;` before the `if` below it, which only the
/// `?`'s arm that goes on reaches.
pub(crate) fn branch_order(tcx: TyCtxt<'_>, branch: HirId) -> Vec<usize> {
    let mut path: Vec<usize> = std::iter::once(branch).chain(tcx.hir_parent_id_iter(branch))
        .map(|id| id.local_id.as_usize()).collect();
    path.reverse();
    path
}

/// The arms' canonical order in a leg: outer first, then by HIR id.
pub(crate) fn sort_leg(tcx: TyCtxt<'_>, leg: &mut Vec<SourceArm>) {
    leg.sort_by_cached_key(|arm| (branch_order(tcx, arm.branch), arm.index));
    leg.dedup();
}

/// Whether `at` is `hir` or inside it.
fn within(tcx: TyCtxt<'_>, at: HirId, hir: HirId) -> bool {
    at == hir || tcx.hir_parent_id_iter(at).any(|p| p == hir)
}

/// A location that only ends scopes on the way out: storage statements,
/// a unit value nothing reads, a drop, a plain jump, the `return`.
fn scope_end(body: &Body<'_>, at: Location) -> bool {
    let data = &body.basic_blocks[at.block];
    match data.statements.get(at.statement_index) {
        Some(st) => match &st.kind {
            StatementKind::StorageDead(_) | StatementKind::StorageLive(_) | StatementKind::Nop | StatementKind::FakeRead(_)
                | StatementKind::PlaceMention(_) => true,
            StatementKind::Assign(a) => a.0.projection.is_empty() && a.0.local != rustc_middle::mir::RETURN_PLACE
                && !body.local_decls[a.0.local].is_user_variable()
                && matches!(&a.1, rustc_middle::mir::Rvalue::Use(rustc_middle::mir::Operand::Constant(c)) if c.ty().is_unit()),
            _ => false,
        },
        None => matches!(data.terminator().kind, TerminatorKind::Drop { .. } | TerminatorKind::Goto { .. } | TerminatorKind::Return
            | TerminatorKind::FalseUnwind { .. } | TerminatorKind::FalseEdge { .. }),
    }
}

pub(crate) struct ExitInputs<'a, 'tcx, C> {
    pub tcx: TyCtxt<'tcx>,
    pub body: &'a Body<'tcx>,
    pub legs: &'a super::legs::LegMap<C>,
    pub decided: &'a [HirId],
    pub exits: &'a [HirExit],
    pub loops: &'a [LoopSpan],
    /// The calls that run and never return (`Routes::diverging`'s
    /// location), and the calls of local closures that never return.
    pub diverging: Vec<(Location, usize)>,
    pub samples: &'a [Sample],
    pub order: &'a ExecOrder,
    /// The switch facts (`BodyFacts::switches`): each test's location,
    /// branch, the arm it commits to and the block it goes to then.
    pub switches: Vec<(Location, HirId, Option<usize>, BasicBlock)>,
}

/// The exit points of a body (`ExitPoint`): every written exit's, and
/// every diverging call's. An exit with no departure (`RV3_EXIT_UNMAPPED`)
/// is left out, with why.
pub(crate) fn exit_points<C>(x: &ExitInputs<'_, '_, C>) -> (Vec<ExitPoint>, Vec<(HirExit, &'static str)>, BTreeSet<Location>) {
    let (tcx, body) = (x.tcx, x.body);
    // The locations the start reaches (imaginary edges too), each with
    // its HIR node.
    let mut all: Vec<Location> = Vec::new();
    {
        let mut seen = BTreeSet::new();
        let mut work = vec![rustc_middle::mir::Location::START];
        while let Some(at) = work.pop() {
            if !seen.insert(at) { continue; }
            all.push(at);
            work.extend(location_successors(body, at));
        }
    }
    all.sort();
    let hir_of: BTreeMap<Location, HirId> = all.iter().map(|&l| (l, body.location_to_hir_id(l))).collect();
    let doms = body.basic_blocks.dominators();
    let mut out: Vec<ExitPoint> = Vec::new();
    let mut heads: Vec<(Option<rustc_middle::mir::BasicBlock>, Option<rustc_span::Span>)> = Vec::new();
    let mut unmapped = Vec::new();
    for e in x.exits {
        // The exit's own code: MIR built for it, or for the `?`'s residual
        // arm (the `branch` call runs on both paths).
        let own_root: Option<HirId> = match e.kind {
            ExitKind::Try => match tcx.hir_node(e.hir) {
                rustc_hir::Node::Expr(rustc_hir::Expr { kind: rustc_hir::ExprKind::Match(_, arms, _), .. }) =>
                    arms.iter().find(|a| matches!(a.body.kind, rustc_hir::ExprKind::Ret(_) | rustc_hir::ExprKind::Break(..))).map(|a| a.body.hir_id),
                _ => None,
            },
            _ => Some(e.hir),
        };
        let own: BTreeSet<Location> = own_root.map(|root| all.iter().copied().filter(|l| within(tcx, hir_of[l], root)).collect()).unwrap_or_default();
        // Its target.
        let loop_of = |t: HirId| { let span = bare(tcx.hir_span(t)); x.loops.iter().position(|lp| bare(lp.span) == span) };
        let target = match e.kind {
            ExitKind::Continue => match e.target.and_then(loop_of) { Some(i) => ExitTarget::LoopHead(i), None => { unmapped.push((*e, "continue of no loop")); continue } },
            ExitKind::Break => match e.target {
                Some(t) => loop_of(t).map_or(ExitTarget::BlockEnd(t), ExitTarget::LoopExit),
                None => { unmapped.push((*e, "break of no target")); continue }
            },
            ExitKind::Return => ExitTarget::Return,
            // (A `?` in a `try` block leaves the block: its residual arm
            // is a `break` out of it.)
            ExitKind::Try => match tcx.hir_node(own_root.unwrap_or(e.hir)) {
                rustc_hir::Node::Expr(rustc_hir::Expr { kind: rustc_hir::ExprKind::Break(dest, _), .. }) =>
                    dest.target_id.ok().map_or(ExitTarget::Return, ExitTarget::BlockEnd),
                _ => ExitTarget::Return,
            },
            ExitKind::Diverge => ExitTarget::Diverge,
        };
        let head = match target { ExitTarget::LoopHead(i) => x.loops[i].head_at.map(|h| h.block), _ => None };
        if matches!(target, ExitTarget::LoopHead(_)) && head.is_none() { unmapped.push((*e, "continue of a loop with no head")); continue; }
        let mut departure: Vec<(Location, Location)> = own.iter()
            .flat_map(|&l| location_successors(body, l).into_iter().map(move |s| (l, s)))
            .filter(|(_, s)| !own.contains(s)).collect();
        let mut departure_samples: Vec<usize> = x.samples.iter().enumerate()
            .filter(|(_, s)| point_locations(s.output).first().is_some_and(|l| own.contains(l))).map(|(i, _)| i).collect();
        if own.is_empty() {
            // (No MIR of its own, a `continue`: its path is the jump back to
            // its loop's head that isn't the loop's own latch, and the scope
            // ends before it; it departs where the code before them ends.)
            // (A `return` or `break` has MIR of its own wherever it runs,
            // its value's store: with none on a path that runs, it is in
            // code that never runs, past a `return` or in an irrefutable
            // pattern's `else`, and has no path to draw.)
            if e.kind != ExitKind::Continue { unmapped.push((*e, "never runs")); continue; }
            let (Some(head), ExitTarget::LoopHead(i)) = (head, target) else { unmapped.push((*e, "no MIR of its own")); continue };
            let latch_span = x.loops[i].span;
            let jumps: Vec<Location> = all.iter().copied().filter(|l| *l == body.terminator_loc(l.block)
                && location_successors(body, *l).contains(&head.start_location()) && doms.dominates(head, l.block)
                && bare(body.source_info(*l).span) != bare(latch_span)).collect();
            let mut seen = BTreeSet::new();
            let mut work = jumps.clone();
            while let Some(at) = work.pop() {
                if !seen.insert(at) { continue; }
                let before: Vec<Location> = if at.statement_index > 0 { vec![Location { block: at.block, statement_index: at.statement_index - 1 }] }
                    else { all.iter().copied().filter(|p| *p == body.terminator_loc(p.block) && location_successors(body, *p).contains(&at)).collect() };
                for p in before {
                    if scope_end(body, p) && !doms.dominates(at.block, p.block) || p.block == at.block && scope_end(body, p) { work.push(p); }
                    else { departure.push((p, at)); }
                }
            }
            // (Several `continue`s of one loop share their way back: each
            // departs where code its arm runs ends.)
            let siblings = x.exits.iter().filter(|o| o.kind == ExitKind::Continue && o.target == e.target).count();
            if siblings > 1 {
                let Some(arm) = e.arm else { unmapped.push((*e, "several continues, no arm")); continue };
                let switch_of = |p: Location| x.switches.iter().any(|(sw, branch, ..)| *sw == p && *branch == arm.branch);
                // (An arm that only leaves has no MIR. A way out of the test
                // itself is of the arm the test says; of a guard's own, if it
                // holds; else of the one arm no other way is of.)
                let taken = |p: Location, q: Location| -> Option<usize> {
                    if let Some(a) = super::control::enclosing_arms(tcx, hir_of[&p], false).into_iter().find(|a| a.branch == arm.branch) { return Some(a.index); }
                    if let Some(k) = x.switches.iter().find_map(|(sw, branch, k, to)| if *sw == p && *branch == arm.branch && *to == q.block { *k } else { None }) { return Some(k); }
                    let rustc_hir::Node::Expr(rustc_hir::Expr { kind: rustc_hir::ExprKind::Match(_, arms, _), .. }) = tcx.hir_node(arm.branch) else { return None };
                    let is_test = p == body.terminator_loc(p.block) && matches!(body[p.block].terminator().kind, TerminatorKind::SwitchInt { .. });
                    // (Its names get their values once its guard holds.)
                    if !is_test { return arms.iter().position(|a| within(tcx, hir_of[&p], a.hir_id)); }
                    let TerminatorKind::SwitchInt { targets, .. } = &body[p.block].terminator().kind else { return None };
                    let holds = targets.iter().next().is_some_and(|(value, no)| value == 0 && no != q.block);
                    arms.iter().position(|a| a.guard.is_some_and(|g| within(tcx, hir_of[&p], g.hir_id))).filter(|_| holds)
                };
                let sure: BTreeSet<usize> = departure.iter().filter_map(|&(p, q)| taken(p, q)).collect();
                departure.retain(|&(p, q)| match taken(p, q) { Some(k) => k == arm.index, None => !sure.contains(&arm.index) && switch_of(p) });
            }
            departure_samples = x.samples.iter().enumerate()
                .filter(|(_, s)| matches!(s.output, SegmentPoint::Edge { from, to } if departure.contains(&(from, to)))
                    || point_locations(s.output).first().is_some_and(|l| departure.iter().any(|(p, _)| p == l) && !x.switches.iter().any(|(sw, ..)| sw == l)))
                .map(|(i, _)| i).collect();
        }
        departure.sort();
        departure.dedup();
        if departure.is_empty() { unmapped.push((*e, "no edge out")); continue; }
        let target_span = match target {
            ExitTarget::LoopExit(i) => Some(x.loops[i].span),
            ExitTarget::BlockEnd(t) => Some(tcx.hir_span(t).source_callsite()),
            _ => None,
        };
        heads.push((head, target_span));
        let mut route: Vec<SourceArm> = super::control::enclosing_arms(tcx, e.hir, false).into_iter()
            .filter(|a| x.decided.contains(&a.branch)).collect();
        for &i in &departure_samples { route.extend(x.samples[i].leg.iter().copied()); }
        sort_leg(tcx, &mut route);
        out.push(ExitPoint { id: ExitId(out.len() as u16), kind: e.kind, hir: Some(e.hir), written: e.at, route, own, departure, departure_samples,
            row: e.row, tail: BTreeSet::new(), stops: BTreeSet::new(), target, stopped_at_code: false });
    }
    // The tails: from each departure to the target, through the scope ends
    // on the way out. A `break`'s path (out of a loop or a block, or a `?`'s
    // out of a `try` block) ends where it meets a path that takes no exit
    // (the code after the loop or block), or past the target's span; a
    // `continue`'s at its loop's head; a `return`'s at the `return`.
    let normal = normal_paths(body, &out);
    for (e, (head, target_span)) in out.iter_mut().zip(heads) {
        let mut work: Vec<(Location, Location)> = e.departure.clone();
        while let Some((from, at)) = work.pop() {
            if e.tail.contains(&at) || e.stops.contains(&at) { continue; }
            // (Never round a back edge: a `continue` stops at its loop's
            // head, and a path never goes round in its own tail.)
            if at.statement_index == 0 && from.block != at.block && doms.dominates(at.block, from.block) {
                if head != Some(at.block) { e.stopped_at_code = true; }
                continue;
            }
            if head == Some(at.block) && at.statement_index == 0 { continue; }
            if let Some(span) = target_span {
                let here = body.source_info(at).span;
                if normal.contains(&at) || !here.is_dummy() && !span.contains(here.source_callsite()) { e.stops.insert(at); continue; }
            }
            if !scope_end(body, at) {
                // (The loop's or block's own code after its value, a
                // coercion of the `break`'s value, is the code after it.)
                let own_span = target_span.is_some_and(|t| bare(body.source_info(at).span) == bare(t));
                if !own_span { e.stopped_at_code = true; }
                e.stops.insert(at);
                continue;
            }
            e.tail.insert(at);
            if matches!(body.basic_blocks[at.block].statements.get(at.statement_index), None)
                && matches!(body.basic_blocks[at.block].terminator().kind, TerminatorKind::Return) { continue; }
            work.extend(location_successors(body, at).into_iter().map(|s| (at, s)));
        }
    }
    // A call that never returns ends its route there (D47).
    for &(at, row) in &x.diverging {
        let departure_samples: Vec<usize> = x.samples.iter().enumerate()
            .filter(|(_, s)| point_locations(s.output).first() == Some(&at)).map(|(i, _)| i).collect();
        let hir = body.location_to_hir_id(at);
        let mut route: Vec<SourceArm> = departure_samples.iter().flat_map(|&i| x.samples[i].leg.iter().copied()).collect();
        sort_leg(tcx, &mut route);
        let (written_row, written_col) = tcx.start_of(body.source_info(at).span.source_callsite());
        out.push(ExitPoint { id: ExitId(out.len() as u16), kind: ExitKind::Diverge, hir: Some(hir), written: (written_row.0, written_col), route, own: BTreeSet::from([at]),
            departure: vec![(at, at)], departure_samples, row, tail: BTreeSet::new(), stops: BTreeSet::new(), target: ExitTarget::Diverge, stopped_at_code: false });
    }
    (out, unmapped, normal)
}

/// The locations the paths that take no exit run: from the start, never
/// through an exit's departure.
pub(crate) fn normal_paths(body: &Body<'_>, exits: &[ExitPoint]) -> BTreeSet<Location> {
    let departures: BTreeSet<(Location, Location)> = exits.iter().flat_map(|e| e.departure.iter().copied()).collect();
    let mut normal: BTreeSet<Location> = BTreeSet::new();
    let mut work = vec![rustc_middle::mir::Location::START];
    while let Some(at) = work.pop() {
        if !normal.insert(at) { continue; }
        work.extend(location_successors(body, at).into_iter().filter(|s| !departures.contains(&(at, *s))));
    }
    normal
}

/// The routes of a body's samples (`RoutedSample`): a sample on exits'
/// tails is on each of those exits' routes (D47), and on its own path too
/// where a path that takes no exit runs it; any other sample is on its
/// path's arms, less those it has left. A path has left an arm once it
/// is past a point every path out of the arm goes through and that isn't
/// in it: past the loop the arm's branch is in (D13: a loop's exits run
/// after its last pass), past the end of a block a `break` in the arm
/// leaves, or past the arm's own edge out (where its branch has no join,
/// the arm that goes on runs on as the leg the branch left).
pub(crate) fn route_samples<C>(x: &ExitInputs<'_, '_, C>, exits: &mut [ExitPoint]) -> Vec<RoutedSample> {
    let (tcx, body) = (x.tcx, x.body);
    let doms = body.basic_blocks.dominators();
    let dominates = |a: Location, b: Location| if a.block == b.block { a.statement_index <= b.statement_index } else { doms.dominates(a.block, b.block) };
    let normal = normal_paths(body, exits);
    // Where each arm is left.
    let mut left_at: BTreeMap<(rustc_hir::ItemLocalId, usize), Vec<Location>> = BTreeMap::new();
    let mut arms: Vec<SourceArm> = x.samples.iter().flat_map(|s| s.leg.iter().copied()).collect();
    sort_leg(tcx, &mut arms);
    for &arm in &arms {
        let (branch, index) = (arm.branch, arm.index);
        let mut at: Vec<Location> = Vec::new();
        // (The arm's switch: the blocks of the arm's entry edges' sources.)
        let switch: Vec<Location> = x.legs.arm(arm).into_iter().flat_map(|a| a.entries.iter())
            .filter_map(|p| match *p { SegmentPoint::Edge { from, .. } => Some(from), _ => None }).collect();
        for lp in &x.order.loops {
            if switch.iter().any(|s| lp.blocks.contains(&s.block)) { at.extend(lp.exit_at.iter().copied()); }
        }
        for e in exits.iter().filter(|e| matches!(e.target, ExitTarget::BlockEnd(_)) && e.route.contains(&arm)) {
            if let ExitTarget::BlockEnd(t) = e.target { if within(tcx, branch, t) { at.extend(e.stops.iter().copied()); } }
        }
        {
            at.extend(x.legs.arm(arm).into_iter().flat_map(|a| a.exits.iter()).filter_map(|p| match *p {
                SegmentPoint::Edge { from, to } if from.block == to.block || !doms.dominates(to.block, from.block) => Some(to),
                _ => None,
            }));
        }
        at.sort();
        at.dedup();
        left_at.insert((branch.local_id, index), at);
    }
    let left = |a: &SourceArm, at: Location| left_at.get(&(a.branch.local_id, a.index)).is_some_and(|ls| ls.iter().any(|l| dominates(*l, at)));
    // (An exit departs from its path's arms there, the ones it hasn't left.)
    for e in exits.iter_mut() {
        let Some(&(from, _)) = e.departure.first() else { continue };
        e.route.retain(|a| !left(a, from));
    }
    let mut out = Vec::new();
    for (index, sample) in x.samples.iter().enumerate() {
        let Some(at) = point_locations(sample.output).first().copied() else { continue };
        let on: Vec<&ExitPoint> = exits.iter().filter(|e| e.tail.contains(&at)).collect();
        for e in &on { out.push(RoutedSample { sample: index, route: e.route.clone(), exit: Some(e.id) }); }
        if !on.is_empty() && !normal.contains(&at) { continue; }
        let mut route: Vec<SourceArm> = sample.leg.iter().copied().filter(|a| !left(a, at)).collect();
        sort_leg(tcx, &mut route);
        out.push(RoutedSample { sample: index, route, exit: None });
    }
    out
}

/// Where the user wrote it. (An incremental build also stores the item a span
/// belongs to, on some spans and not on others.)
fn bare(span: rustc_span::Span) -> rustc_span::Span {
    span.source_callsite().with_parent(None)
}
