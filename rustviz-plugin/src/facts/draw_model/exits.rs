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

use super::super::legs::Sample;
use super::super::schema::SegmentPoint;
use super::super::SourceArm;
use super::exec::{location_successors, ExecOrder};
use super::{point_locations, ExitKind, HirExit, LoopSpan};
use rustc_hir::HirId;
use rustc_middle::mir::{Body, Location, StatementKind, TerminatorKind};
use rustc_middle::ty::TyCtxt;
use rustc_utils::BodyExt;
use std::collections::{BTreeMap, BTreeSet};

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

/// The arms' canonical order in a leg: outer first, then by HIR id.
pub(crate) fn sort_leg(tcx: TyCtxt<'_>, leg: &mut Vec<SourceArm>) {
    leg.sort_by_key(|arm| (tcx.hir_parent_iter(arm.branch).count(), arm.branch.local_id.as_usize(), arm.index));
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
    pub legs: &'a super::super::legs::LegMap<C>,
    pub decided: &'a [HirId],
    pub exits: &'a [HirExit],
    pub loops: &'a [LoopSpan],
    /// The calls that run and never return (`Routes::diverging`'s
    /// location), and the calls of local closures that never return.
    pub diverging: Vec<(Location, usize)>,
    pub samples: &'a [Sample],
    pub order: &'a ExecOrder,
    /// The switch facts (`BodyFacts::switches`): each test's location,
    /// branch and the arm it commits to.
    pub switches: Vec<(Location, HirId, Option<usize>)>,
    /// The branches that test a loop each pass (`loop_branches`).
    pub loop_tests: &'a [HirId],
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
        let loop_of = |t: HirId| { let span = tcx.hir_span(t).source_callsite(); x.loops.iter().position(|lp| lp.span == span) };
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
                && body.source_info(*l).span.source_callsite() != latch_span).collect();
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
                let switch_of = |p: Location| x.switches.iter().any(|(sw, branch, _)| *sw == p && *branch == arm.branch);
                departure.retain(|(p, _)| super::super::control::enclosing_arms(tcx, hir_of[p], false).contains(&arm) || switch_of(*p));
            }
            departure_samples = x.samples.iter().enumerate()
                .filter(|(_, s)| matches!(s.output, SegmentPoint::Edge { from, to } if departure.contains(&(from, to)))
                    || point_locations(s.output).first().is_some_and(|l| departure.iter().any(|(p, _)| p == l) && !x.switches.iter().any(|(sw, _, _)| sw == l)))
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
        let mut route: Vec<SourceArm> = super::super::control::enclosing_arms(tcx, e.hir, false).into_iter()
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
                let own_span = target_span.is_some_and(|t| body.source_info(at).span.source_callsite() == t);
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
        let pos = tcx.sess.source_map().lookup_char_pos(body.source_info(at).span.source_callsite().lo());
        out.push(ExitPoint { id: ExitId(out.len() as u16), kind: ExitKind::Diverge, hir: Some(hir), written: (pos.line, pos.col.0 + 1), route, own: BTreeSet::from([at]),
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
/// How a path leaves an arm (`Routing::left`): past the loop the arm's
/// branch is in, past the end of a block a `break` in the arm leaves, or
/// past the arm's own edge out.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum LeftBy { Loop, Break, Edge }

/// The routes of a body's samples, with where their paths leave arms.
pub(crate) struct Routing {
    pub routed: Vec<RoutedSample>,
    /// Per arm (branch, index), the locations its paths have left it from.
    left_at: BTreeMap<(rustc_hir::ItemLocalId, usize), Vec<(Location, LeftBy)>>,
    /// The arms some sample's path has left past their loop: the path goes
    /// on as the leg the loop left (the arms of a `while` or `for` test
    /// that ends the loop, a loop's `if c { break; }` arm).
    pub going_on: Vec<SourceArm>,
    /// The arms some sample's path has left by the arm's own edge out,
    /// where the arm's branch is no longer what divides it (the other arms
    /// leave): from `to` on, its path is the leg the branch left.
    pub rejoins: Vec<(SourceArm, Location)>,
    /// geo6c (D13): the exit arms of loop heads (`head_exit_arm`): no route
    /// runs in them; their path is the leg the loop leaves, after its last
    /// pass.
    pub head_exits: Vec<SourceArm>,
}

/// geo6c (D13): the arm by which a `while` or `for` head leaves its loop:
/// the `else { break }` a `while` (or `while let`) lowers to, and a `for`
/// loop's `None => break`. No code of the student's runs in it: its path
/// is the leg the loop leaves, drawn after the loop's last pass.
pub(crate) fn head_exit_arm(tcx: TyCtxt<'_>, arm: &SourceArm) -> bool {
    match tcx.hir_node(arm.branch) {
        rustc_hir::Node::Expr(e) => match e.kind {
            // (The facts key a `while`'s test by its loop: arm 1 breaks.)
            rustc_hir::ExprKind::Loop(_, _, rustc_hir::LoopSource::While, _) => arm.index == 1,
            rustc_hir::ExprKind::If(..) => arm.index == 1 && e.span.is_desugaring(rustc_span::DesugaringKind::WhileLoop),
            rustc_hir::ExprKind::Match(_, arms, rustc_hir::MatchSource::ForLoopDesugar) =>
                arms.get(arm.index).is_some_and(|a| matches!(a.body.kind, rustc_hir::ExprKind::Break(..))),
            _ => false,
        },
        _ => false,
    }
}

/// The successors of a block a path can take: all of them, except where
/// the block switches on a constant, `if true`, whose other edges no path
/// takes (MIR keeps them for the borrow checker, D15).
fn live_successors(body: &Body<'_>, block: rustc_middle::mir::BasicBlock) -> Vec<rustc_middle::mir::BasicBlock> {
    use rustc_middle::mir::{Operand, Rvalue};
    let data = &body.basic_blocks[block];
    let term = data.terminator();
    if let TerminatorKind::SwitchInt { discr, targets } = &term.kind {
        // (The constant itself, or a local this block last set to one,
        // `_2 = const true; switchInt(move _2)`.)
        let constant = match discr {
            Operand::Constant(c) => Some(c.const_),
            Operand::Copy(p) | Operand::Move(p) if p.projection.is_empty() => data.statements.iter().rev().find_map(|st| match &st.kind {
                StatementKind::Assign(a) if a.0.local == p.local => Some(match &a.1 {
                    Rvalue::Use(Operand::Constant(c)) if a.0.projection.is_empty() => Some(c.const_),
                    _ => None,
                }),
                _ => None,
            }).flatten(),
            _ => None,
        };
        if let Some(value) = constant.filter(|c| c.ty().is_bool()).and_then(|c| c.try_to_bool()) { return vec![targets.target_for_value(u128::from(value))]; }
    }
    term.successors().collect()
}

/// Whether every path that runs from the body's start to `to` goes
/// through `through` (`live_successors`).
fn runs_through(body: &Body<'_>, through: rustc_middle::mir::BasicBlock, to: rustc_middle::mir::BasicBlock) -> bool {
    let start = rustc_middle::mir::START_BLOCK;
    if start == through { return true; }
    let (mut seen, mut work) = (BTreeSet::new(), vec![start]);
    while let Some(b) = work.pop() {
        if b == to { return false; }
        if b == through || !seen.insert(b) { continue; }
        work.extend(live_successors(body, b));
    }
    // (Not reached at all: no path runs it.)
    seen.contains(&to) || true
}

impl Routing {
    /// Whether the path at `at` has left `arm`, and how.
    pub(crate) fn left(&self, body: &Body<'_>, arm: &SourceArm, at: Location) -> Option<LeftBy> {
        if self.head_exits.contains(arm) { return Some(LeftBy::Loop); }
        let doms = body.basic_blocks.dominators();
        // (geo6e: or on every path that runs: a constant condition's other
        // edge, `if true`'s `else`, is no path; past the arm's edge out of
        // a nested `if true { if true { … } }` the path has left both.)
        let dominates = |a: Location, b: Location| if a.block == b.block { a.statement_index <= b.statement_index }
            else { doms.dominates(a.block, b.block) || runs_through(body, a.block, b.block) };
        self.left_at.get(&(arm.branch.local_id, arm.index))?.iter().filter(|(l, _)| dominates(*l, at)).map(|(_, by)| *by).min()
    }

    /// A leg's arms the path at `at` is still in.
    pub(crate) fn route_at(&self, tcx: TyCtxt<'_>, body: &Body<'_>, leg: &[SourceArm], at: Location) -> Vec<SourceArm> {
        let mut route: Vec<SourceArm> = leg.iter().copied().filter(|a| self.left(body, a, at).is_none()).collect();
        sort_leg(tcx, &mut route);
        route
    }
}

/// The routes of a body's samples (`RoutedSample`): a sample on an exit's
/// tail that no path without an exit runs is on that exit's route (D47);
/// any other sample is on its path's arms, less those it has left. A path
/// has left an arm once it is past a point every path out of the arm goes
/// through and that isn't in it: past the loop the arm's branch is in
/// (D13: a loop's exits run after its last pass), past the end of a block
/// a `break` in the arm leaves, or past the arm's own edge out (where the
/// branch's other arms leave, the arm that goes on runs on as the leg the
/// branch left).
pub(crate) fn route_samples<C>(x: &ExitInputs<'_, '_, C>, exits: &mut [ExitPoint]) -> Routing {
    let (tcx, body) = (x.tcx, x.body);
    let doms = body.basic_blocks.dominators();
    let normal = normal_paths(body, exits);
    let hir_of: BTreeMap<Location, HirId> = normal.iter().map(|&l| (l, body.location_to_hir_id(l))).collect();
    // Where each arm is left.
    let mut left_at: BTreeMap<(rustc_hir::ItemLocalId, usize), Vec<(Location, LeftBy)>> = BTreeMap::new();
    let mut arms: Vec<SourceArm> = x.samples.iter().flat_map(|s| s.leg.iter().copied()).collect();
    sort_leg(tcx, &mut arms);
    for &arm in &arms {
        let (branch, index) = (arm.branch, arm.index);
        let mut at: Vec<(Location, LeftBy)> = Vec::new();
        // (The arm's switch: the blocks of the arm's entry edges' sources.)
        let switch: Vec<Location> = x.legs.arm(arm).into_iter().flat_map(|a| a.entries.iter())
            .filter_map(|p| match *p { SegmentPoint::Edge { from, .. } => Some(from), _ => None }).collect();
        for lp in &x.order.loops {
            if switch.iter().any(|s| lp.blocks.contains(&s.block)) { at.extend(lp.exit_at.iter().map(|l| (*l, LeftBy::Loop))); }
        }
        // (A `break` leaves every arm inside the loop or block it targets at
        // its target: past there its path is the leg that loop or block is
        // on, even where the loop never goes round, `loop { if c { break; }
        // …; return; }`. geo6c, D47: a break route draws nothing past it.)
        for e in exits.iter().filter(|e| matches!(e.target, ExitTarget::BlockEnd(_) | ExitTarget::LoopExit(_)) && e.route.contains(&arm)) {
            let inside = match e.target {
                ExitTarget::BlockEnd(t) => within(tcx, branch, t),
                ExitTarget::LoopExit(i) => x.loops[i].span.contains(tcx.hir_span(branch).source_callsite()),
                _ => false,
            };
            if inside { at.extend(e.stops.iter().map(|l| (*l, LeftBy::Break))); }
        }
        let edges: Vec<(Location, LeftBy)> = x.legs.arm(arm).into_iter().flat_map(|a| a.exits.iter()).filter_map(|p| match *p {
            SegmentPoint::Edge { from, to } if from.block == to.block || !doms.dominates(to.block, from.block) => Some((to, LeftBy::Edge)),
            _ => None,
        }).collect();
        // (An arm the facts give no edge out of, a `?`'s value arm, ends
        // where its own MIR does: the edges from it to code it doesn't
        // enclose. Not a loop test's, whose arms go round.)
        if edges.is_empty() && !x.loop_tests.contains(&branch) {
            let region: BTreeSet<Location> = hir_of.iter().filter(|(_, h)| super::super::control::enclosing_arms(tcx, **h, false).contains(&arm))
                .map(|(l, _)| *l).collect();
            // (Not an exit's way out of it: its path leaves by that exit.)
            let departures: BTreeSet<(Location, Location)> = exits.iter().flat_map(|e| e.departure.iter().copied()).collect();
            // (Nor a location MIR interleaves with the arm's own code, a
            // temporary's storage end, from which the path comes back into
            // it: one from which no forward path gets back.)
            let comes_back = |from: Location| {
                let (mut seen, mut work) = (BTreeSet::new(), vec![from]);
                while let Some(at) = work.pop() {
                    if region.contains(&at) { return true; }
                    if !seen.insert(at) { continue; }
                    work.extend(location_successors(body, at).into_iter()
                        .filter(|n| n.block == at.block || !doms.dominates(n.block, at.block)));
                }
                false
            };
            at.extend(region.iter().flat_map(|&l| location_successors(body, l).into_iter().map(move |s| (l, s)))
                .filter(|(l, s)| !region.contains(s) && !departures.contains(&(*l, *s)) && !comes_back(*s)).map(|(_, s)| (s, LeftBy::Edge)));
        }
        at.extend(edges);
        at.sort();
        at.dedup();
        left_at.insert((branch.local_id, index), at);
    }
    // (Also a head that never goes round, whose body always leaves the
    // function, `for s in v { return s.len(); }`: no other path reaches
    // the loop's exit, so the head's exit arm is no path of its own there;
    // it is the leg the loop is on. Where a `break` reaches that exit too,
    // the test is a branch like an `if`'s, whose arms meet past the loop.)
    let breaks_to = |arm: &SourceArm| {
        let span = tcx.hir_span(arm.branch).source_callsite();
        let Some((i, _)) = x.loops.iter().enumerate().filter(|(_, l)| l.span.contains(span)).min_by_key(|(_, l)| l.span.hi() - l.span.lo())
            else { return true };
        exits.iter().any(|e| matches!(e.target, ExitTarget::LoopExit(t) if t == i) && !e.route.contains(arm))
    };
    let head_exits: Vec<SourceArm> = arms.iter().copied()
        .filter(|a| head_exit_arm(tcx, a) && (x.loop_tests.contains(&a.branch) || !breaks_to(a))).collect();
    let mut routing = Routing { routed: Vec::new(), left_at, going_on: Vec::new(), rejoins: Vec::new(), head_exits };
    // (An exit departs from its path's arms there, the ones it hasn't left.)
    for e in exits.iter_mut() {
        let Some(&(from, _)) = e.departure.first() else { continue };
        e.route.retain(|a| routing.left(body, a, from).is_none());
    }
    for (index, sample) in x.samples.iter().enumerate() {
        let Some(at) = point_locations(sample.output).first().copied() else { continue };
        let on: Vec<&ExitPoint> = exits.iter().filter(|e| e.tail.contains(&at)).collect();
        for e in &on { routing.routed.push(RoutedSample { sample: index, route: e.route.clone(), exit: Some(e.id) }); }
        if !on.is_empty() && !normal.contains(&at) { continue; }
        for a in &sample.leg {
            match routing.left(body, a, at) {
                Some(LeftBy::Loop) if !routing.going_on.contains(a) => routing.going_on.push(*a),
                Some(LeftBy::Edge) if !routing.rejoins.iter().any(|(r, _)| r == a) => {
                    let to = routing.left_at[&(a.branch.local_id, a.index)].iter().filter(|(_, by)| *by == LeftBy::Edge).map(|(l, _)| *l)
                        .find(|l| if l.block == at.block { l.statement_index <= at.statement_index } else { doms.dominates(l.block, at.block) });
                    if let Some(to) = to { routing.rejoins.push((*a, to)); }
                }
                _ => {}
            }
        }
        let route = routing.route_at(tcx, body, &sample.leg, at);
        routing.routed.push(RoutedSample { sample: index, route, exit: None });
    }
    // (An arm entered by several edges, a pattern's alternatives, whose
    // path is the only one past its edge out (`let (A(x) | B(x)) = t else {
    // return };`): it rejoins the leg the branch left there too, though no
    // one entry edge dominates the code after it.)
    // (Its path goes on there: the first point every path to which takes one
    // of its entries while none of them alone dominates it.)
    for &arm in &arms {
        if routing.rejoins.iter().any(|(r, _)| *r == arm) || x.loop_tests.contains(&arm.branch) { continue; }
        let entries: BTreeSet<(Location, Location)> = x.legs.arm(arm).into_iter().flat_map(|a| a.entries.iter())
            .filter_map(|p| match *p { SegmentPoint::Edge { from, to } => Some((from, to)), _ => None }).collect();
        if entries.len() < 2 { continue; }
        let (mut avoided, mut work) = (BTreeSet::new(), vec![Location::START]);
        while let Some(at) = work.pop() {
            if !avoided.insert(at) { continue; }
            work.extend(location_successors(body, at).into_iter().filter(|s| !entries.contains(&(at, *s))));
        }
        let alone = |l: &Location| entries.iter().any(|(_, to)| if to.block == l.block { to.statement_index <= l.statement_index } else { doms.dominates(to.block, l.block) });
        let to = normal.iter().filter(|l| !avoided.contains(l) && !alone(l))
            .min_by_key(|l| (x.order.key(SegmentPoint::Before(**l)), **l)).copied();
        if let Some(to) = to { routing.rejoins.push((arm, to)); }
    }
    routing
}
