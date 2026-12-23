//! Connect the arms drawn for a HIR construct to the edges of its borrowck
//! MIR. Locations and successors are body-local. A match can make several
//! tests before committing to a body (notably a guard), so the mapping is
//! many-to-one and a test need not commit to any arm at all.

use super::rows::{real_predecessors, real_successor_blocks};
use rustc_data_structures::fx::FxIndexMap;
use super::schema::{SwitchEdge, SwitchExit};
use rustc_hir::{Arm, ExprKind, HirId, Node};
use rustc_middle::mir::{BasicBlock, Body, Local, Location, Operand, StatementKind, TerminatorKind};
use rustc_middle::ty::TyCtxt;
use rustc_utils::BodyExt;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub struct SourceArm {
    pub branch: HirId,
    pub index: usize,
}

/// The synthetic if in a while loop tests whether that loop iterates.
fn enclosing_while(tcx: TyCtxt<'_>, decision: HirId) -> Option<HirId> {
    let Node::Expr(expr) = tcx.hir_node(decision) else { return None };
    let ExprKind::If(..) = expr.kind else { return None };
    let mut parents = tcx.hir_parent_iter(decision);
    let (_, Node::Block(block)) = parents.next()? else { return None };
    if block.expr?.hir_id != decision { return None; }
    let (_, Node::Expr(parent)) = parents.next()? else { return None };
    matches!(parent.kind, ExprKind::Loop(_, _, rustc_hir::LoopSource::While, _)).then_some(parent.hir_id)
}

/// The compiler's `None` successor breaks out of this particular `for` loop.
pub(crate) fn iterator_exhaustion(tcx: TyCtxt<'_>, body: &Body<'_>, successor: Location) -> Option<HirId> {
    let Node::Expr(expr) = tcx.hir_node(body.location_to_hir_id(successor)) else { return None };
    let ExprKind::Break(dest, None) = expr.kind else { return None };
    (expr.span.is_desugaring(rustc_span::DesugaringKind::ForLoop)).then(|| dest.target_id.ok()).flatten()
}

/// The branch bodies enclosing a MIR instruction's compiler source scope.
/// A match guard is evaluated before entry into the arm body. A let-else
/// success can instead be witnessed by the assignment to its pattern.
/// For layout, declarations evaluated in a condition are drawn with
/// that condition's bindings. That association is never an entry edge.
pub(crate) fn enclosing_arms(tcx: TyCtxt<'_>, id: HirId, declaration_layout: bool) -> Vec<SourceArm> {
    enclosing_arms_with(tcx, id, declaration_layout, |_| false)
}

pub(super) fn enclosing_arms_with(tcx: TyCtxt<'_>, id: HirId, declaration_layout: bool, draws_short_circuit: impl Fn(HirId) -> bool) -> Vec<SourceArm> {
    let mut arms = Vec::new();
    let mut child = id;
    let mut body_arm = None;
    let declaration = matches!(tcx.hir_node(id), Node::Pat(_));
    for (parent, node) in tcx.hir_parent_iter(id) {
        let arm = match node {
            Node::Expr(e) => match e.kind {
                ExprKind::If(cond, then, _) if child == then.hir_id || declaration_layout && child == cond.hir_id => Some(0),
                ExprKind::If(_, _, Some(els)) if child == els.hir_id => Some(1),
                ExprKind::Binary(_, _, rhs) if child == rhs.hir_id && draws_short_circuit(parent) => Some(0),
                ExprKind::Match(_, arms, _) if body_arm == Some(child) => arms.iter().position(|a| a.hir_id == child),
                _ => None,
            },
            Node::Arm(a) => {
                body_arm = (child == a.body.hir_id
                    || declaration && child == a.pat.hir_id && (declaration_layout || a.guard.is_none())
                    || declaration_layout && a.guard.is_some_and(|guard| guard.hir_id == child))
                .then_some(parent);
                None
            }
            Node::LetStmt(stmt) if stmt.els.is_some() => {
                if stmt.els.is_some_and(|e| child == e.hir_id) {
                    Some(0)
                } else if child == stmt.pat.hir_id {
                    Some(1)
                } else {
                    None
                }
            }
            _ => None,
        };
        if let Some(index) = arm {
            arms.push(SourceArm { branch: enclosing_while(tcx, parent).unwrap_or(parent), index });
        }
        child = parent;
    }
    arms
}

/// The guarded `match` arm whose pattern or guard `id` is in (`Some(ref s)
/// if n > 2`): that code runs on the way into the arm, after the scrutinee's
/// test chose it and before the guard decides; a failing guard goes on to the
/// next arm from there.
/// (MIR gives the guard's bindings the arm's own scope: `span`, the
/// statement's source, says they are the pattern's.)
pub(crate) fn guarded_arm_attempt(tcx: TyCtxt<'_>, id: HirId, span: rustc_span::Span) -> Option<SourceArm> {
    let mut child = id;
    let mut attempt = match tcx.hir_node(id) {
        Node::Arm(a) if a.guard.is_some_and(|guard| guard.span.contains(span)) || a.guard.is_some() && a.pat.span.contains(span) => Some(id),
        _ => None,
    };
    for (parent, node) in tcx.hir_parent_iter(id) {
        match node {
            Node::Arm(a) if a.guard.is_some_and(|guard| guard.hir_id == child) || a.guard.is_some() && child == a.pat.hir_id => attempt = Some(parent),
            Node::Arm(_) => attempt = None,
            // (`Some(s) if gate? => ..`: the match a `?` stands for is
            // itself in the guard. Look on for the arm the guard is of.)
            Node::Expr(e) => if matches!(e.kind, ExprKind::Match(..)) && attempt.is_none() && crate::text_oracle::v2::enabled() {
            } else if let ExprKind::Match(_, arms, _) = e.kind {
                return attempt.and_then(|arm| arms.iter().position(|a| a.hir_id == arm))
                    .map(|index| SourceArm { branch: enclosing_while(tcx, parent).unwrap_or(parent), index });
            } else if matches!(e.kind, ExprKind::Closure(..)) { return None; },
            _ => {}
        }
        child = parent;
    }
    None
}

struct Decision {
    owner: HirId,
    /// A switch on the value of the complete boolean condition (before
    /// lowering a pattern or short-circuit expression into several tests).
    direct_bool: bool,
}

/// The construct whose condition this switch evaluates. The compiler sets
/// the lint root at each HIR-to-MIR lowering scope for the plugin.
fn decision(tcx: TyCtxt<'_>, body: &Body<'_>, at: Location) -> Option<Decision> {
    let id = body.location_to_hir_id(at);
    // then_else_break tests a Move of the temporary holding the whole
    // condition. A match used as that condition also has pattern switches
    // in the very same lint scope. Those test the scrutinee or a pattern
    // temporary, not the temporary for the match expression's result.
    let span = body.source_info(at).span;
    let tests_value = matches!(&body[at.block].terminator().kind,
        TerminatorKind::SwitchInt { discr: Operand::Move(p), .. }
        if p.as_local().is_some_and(|l| body.local_decls[l].source_info.span == span)
            && tcx.hir_span(id) == span);
    let mut child = id;
    let mut guard = false;
    for (owner, node) in std::iter::once((id, tcx.hir_node(id))).chain(tcx.hir_parent_iter(id)) {
        match node {
            Node::Expr(e) => match e.kind {
                ExprKind::If(cond, ..) if owner != id && cond.hir_id == child || owner == id && !tests_value => {
                    let direct_bool = tests_value && id == cond.hir_id
                        && !matches!(cond.kind, ExprKind::Let(_))
                        && body.source_info(at).span == cond.span;
                    return Some(Decision { owner, direct_bool });
                }
                ExprKind::Match(scrutinee, _, _) if owner == id && !tests_value || scrutinee.hir_id == child || guard => {
                    return Some(Decision { owner, direct_bool: false })
                }
                ExprKind::If(..) | ExprKind::Match(..) if owner != id => return None,
                ExprKind::Closure(..) => return None,
                _ => {}
            },
            Node::Arm(arm) => guard = arm.guard.is_some_and(|g| g.hir_id == child),
            Node::LetStmt(stmt)
                if stmt.els.is_some()
                    && (owner == id || child == stmt.pat.hir_id || stmt.init.is_some_and(|e| child == e.hir_id)) =>
            {
                return Some(Decision { owner, direct_bool: false })
            }
            _ => {}
        }
        child = owner;
    }
    None
}

/// rustc puts the candidate pattern's span on its pre-binding FalseEdge.
/// For an unguarded leaf the real edge commits to this arm, even when
/// the body is just a continue and has no instruction of its own.
pub(super) fn candidate(tcx: TyCtxt<'_>, body: &Body<'_>, loc: Location) -> Option<SourceArm> {
    let term = body[loc.block].terminator();
    if loc != body.terminator_loc(loc.block) || !matches!(term.kind, TerminatorKind::FalseEdge { .. }) {
        return None;
    }
    let branch = body.location_to_hir_id(loc);
    if let Node::LetStmt(stmt) = tcx.hir_node(branch) {
        // A successful let-else without bindings can have no other MIR
        // instruction before the continuation following the statement.
        return (stmt.els.is_some() && stmt.pat.span == term.source_info.span).then_some(SourceArm { branch, index: 1 });
    }
    if let Node::Expr(expr) = tcx.hir_node(branch) {
        if let ExprKind::Match(_, arms, _) = expr.kind {
            let (index, arm) = unique_pattern(arms, |arm| arm.pat.span == term.source_info.span)?;
            return arm.guard.is_none().then_some(SourceArm { branch, index });
        }
    }
    // The successful candidate of a single `if let` commits to its
    // then arm. A candidate in a let-chain can still fail a later test.
    std::iter::once((branch, tcx.hir_node(branch))).chain(tcx.hir_parent_iter(branch))
        .find_map(|(branch, node)| {
            let Node::Expr(expr) = node else { return None };
            let ExprKind::If(cond, ..) = expr.kind else { return None };
            let ExprKind::Let(binding) = cond.kind else { return None };
            (binding.pat.span == term.source_info.span).then_some(SourceArm { branch: enclosing_while(tcx, branch).unwrap_or(branch), index: 0 })
        })
}

/// lv3: the arm a match's dispatch `FalseEdge` commits to, guarded or not
/// (`candidate` leaves a guarded arm out: its guard can still fail): the arm
/// whose pattern the edge tests. Its real target is the arm's own first
/// block, before its bindings and guard.
pub(super) fn dispatch_arm(tcx: TyCtxt<'_>, body: &Body<'_>, loc: Location) -> Option<SourceArm> {
    let term = body[loc.block].terminator();
    if loc != body.terminator_loc(loc.block) || !matches!(term.kind, TerminatorKind::FalseEdge { .. }) {
        return None;
    }
    let branch = body.location_to_hir_id(loc);
    if let Node::Expr(expr) = tcx.hir_node(branch) {
        if let ExprKind::Match(_, arms, _) = expr.kind {
            let (index, _) = unique_pattern(arms, |arm| arm.pat.span == term.source_info.span)?;
            return Some(SourceArm { branch, index });
        }
    }
    candidate(tcx, body, loc)
}

/// lv3: the arm's pattern has an or-pattern (`A | B`, at any depth): its
/// alternatives bind on separate paths, each its own way into the arm's
/// code, so no one edge is the arm's entry.
/// lv3: a match the compiler writes (`?`, `for`, `.await`): its arms' MIR
/// order need not be its HIR order, so no observation is keyed to them.
pub(super) fn desugared_match(tcx: TyCtxt<'_>, branch: HirId) -> bool {
    matches!(tcx.hir_node(branch), Node::Expr(e) if matches!(e.kind, ExprKind::Match(_, _, source) if source != rustc_hir::MatchSource::Normal))
}

pub(super) fn arm_has_or_pattern(tcx: TyCtxt<'_>, arm: SourceArm) -> bool {
    fn let_pat<'h>(cond: &'h rustc_hir::Expr<'h>) -> Option<&'h rustc_hir::Pat<'h>> { match cond.kind {
        ExprKind::Let(binding) => Some(binding.pat),
        ExprKind::DropTemps(inner) => match inner.kind { ExprKind::Let(binding) => Some(binding.pat), _ => None },
        _ => None,
    } }
    let pat = match tcx.hir_node(arm.branch) {
        Node::Expr(expr) => match expr.kind {
            ExprKind::Match(_, arms, _) => arms.get(arm.index).map(|a| a.pat),
            ExprKind::If(cond, ..) => let_pat(cond),
            // (A `while let`'s arm is keyed by its loop, `enclosing_while`.)
            ExprKind::Loop(block, ..) => match block.expr.map(|e| e.kind) {
                Some(ExprKind::If(cond, ..)) => let_pat(cond),
                _ => None,
            },
            _ => None,
        },
        Node::LetStmt(stmt) => Some(stmt.pat),
        _ => None,
    };
    pat.is_some_and(|p| !p.walk_short(|q| !matches!(q.kind, rustc_hir::PatKind::Or(_))))
}

fn unique_pattern<'hir>(arms: &'hir [Arm<'hir>], matches: impl Fn(&Arm<'hir>) -> bool) -> Option<(usize, &'hir Arm<'hir>)> {
    let mut matching = arms.iter().enumerate().filter(|(_, a)| matches(a));
    let first = matching.next()?;
    matching.next().is_none().then_some(first)
}

/// Source scopes can belong to the decision while MIR is still doing
/// bookkeeping in the selected successor. Consult the candidate boundary
/// and the switch's actual incoming edge for those instructions.
pub(crate) fn location_arms(tcx: TyCtxt<'_>, body: &Body<'_>, facts: &super::BodyFacts, at: Location) -> Vec<SourceArm> {
    let id = body.location_to_hir_id(at);
    let mut path = enclosing_arms_with(tcx, id, false, |branch| facts.short_circuit_branches.contains(&branch));
    if let Some(a) = candidate(tcx, body, at) {
        path.push(a);
    }
    let incoming = super::rows::real_predecessors(body, at.block);
    let mut arms = incoming.iter().map(|&bb| {
        let pred = body.terminator_loc(bb);
        facts.entered(pred, Some(at.block.start_location())).or_else(|| candidate(tcx, body, pred))
    });
    if let Some(Some(a)) = arms.next() {
        if arms.all(|other| other == Some(a)) && (a.branch == id || tcx.hir_parent_id_iter(id).any(|parent| parent == a.branch)) {
            path.push(a);
        }
    }
    path
}

/// Follow a successor through bookkeeping and real gotos to the first
/// instruction in a source arm. Stop at another decision: passing the
/// first pattern test of a guarded arm does not establish guard success.
fn entered_arm(
    tcx: TyCtxt<'_>,
    body: &Body<'_>,
    owner: HirId,
    target: BasicBlock,
    bindings: &super::BodyBindings,
    scopes: &mut rustc_data_structures::fx::FxHashMap<HirId, Vec<SourceArm>>,
) -> Option<usize> {
    let mut block = target;
    let mut seen = BTreeSet::new();
    while seen.insert(block) {
        let data = &body.basic_blocks[block];
        for statement_index in 0..=data.statements.len() {
            let loc = Location { block, statement_index };
            if let Some(arm) = candidate(tcx, body, loc).filter(|a| a.branch == owner) {
                return Some(arm.index);
            }
            if let (Node::LetStmt(stmt), Some(rustc_middle::mir::StatementKind::Assign(assign))) =
                (tcx.hir_node(owner), data.statements.get(statement_index).map(|s| &s.kind))
            {
                let mut binds = false;
                stmt.pat.each_binding_or_first(&mut |_, id, _, _| {
                    binds |= bindings.declarations.get(&id) == Some(&assign.0.local);
                });
                if binds && assign.0.projection.is_empty() {
                    return Some(1);
                }
            }
            let id = body.location_to_hir_id(loc);
            // MIR lowers an absent else to an assignment of unit in the if
            // expression's own source scope (builder/expr/into.rs).
            if let Node::Expr(e) = tcx.hir_node(id) {
                if id == owner && matches!(e.kind, ExprKind::If(_, _, None))
                    && body.source_info(loc).span == e.span.shrink_to_hi()
                    && data.statements.get(statement_index).is_some_and(|s| matches!(&s.kind,
                        rustc_middle::mir::StatementKind::Assign(a) if matches!(&a.1,
                            rustc_middle::mir::Rvalue::Use(rustc_middle::mir::Operand::Constant(c)) if c.const_.ty().is_unit())))
                { return Some(1); }
            }
            let arms = scopes.entry(id).or_insert_with(|| enclosing_arms(tcx, id, false));
            if let Some(a) = arms.iter().find(|a| a.branch == enclosing_while(tcx, owner).unwrap_or(owner)) {
                return Some(a.index);
            }
        }
        // Only follow a real unconditional continuation. A backedge to
        // the test cannot commit to an arm on this iteration.
        let next = real_successor_blocks(body, block);
        let [target] = next.as_slice() else { break };
        if body.basic_blocks.dominators().dominates(*target, block) {
            break;
        }
        block = *target;
    }
    None
}

/// rustc lowers a string pattern to MatchCmp followed by a boolean test
/// of the call destination. Its source span identifies the pattern within
/// this match even when the true edge leads into a guard.
fn tested_pattern<'tcx>(tcx: TyCtxt<'tcx>, body: &Body<'tcx>, switch: Location, discr: &Operand<'tcx>, owner: HirId) -> Option<usize> {
    let Node::Expr(e) = tcx.hir_node(owner) else { return None };
    let ExprKind::Match(_, arms, _) = e.kind else { return None };
    if switch.statement_index != 0 { return None; }
    let incoming = super::rows::real_predecessors(body, switch.block);
    if incoming.len() != 1 { return None; }
    let bb = *incoming.first()?;
    let term = body[bb].terminator();
    let TerminatorKind::Call { call_source: rustc_middle::mir::CallSource::MatchCmp, destination, target: Some(target), .. }
        = term.kind else { return None };
    if target != switch.block || discr.place() != Some(destination) || body.location_to_hir_id(body.terminator_loc(bb)) != owner {
        return None;
    }
    let (index, _) = unique_pattern(arms, |arm| {
        let mut found = false;
        arm.pat.walk_always(|p| found |= p.span == term.source_info.span);
        found
    })?;
    Some(index)
}

/// The written exits in a match's arms whose path leaves the match: each
/// `return`, and a `break` or `continue` of a loop or block around it.
fn departures(tcx: TyCtxt<'_>, of: &rustc_hir::Expr<'_>) -> BTreeSet<rustc_span::Span> {
    struct Exits<'tcx> { tcx: TyCtxt<'tcx>, of: HirId, out: BTreeSet<rustc_span::Span> }
    impl<'h> rustc_hir::intravisit::Visitor<'h> for Exits<'_> {
        fn visit_expr(&mut self, e: &'h rustc_hir::Expr<'h>) {
            let leaves = match e.kind {
                ExprKind::Ret(_) => true,
                ExprKind::Break(to, _) | ExprKind::Continue(to) => to.target_id.is_ok_and(|id|
                    !self.tcx.hir_parent_id_iter(id).any(|parent| parent == self.of)),
                _ => false,
            };
            if leaves { self.out.insert(e.span); }
            rustc_hir::intravisit::walk_expr(self, e);
        }
    }
    let mut exits = Exits { tcx, of: of.hir_id, out: BTreeSet::new() };
    rustc_hir::intravisit::Visitor::visit_expr(&mut exits, of);
    exits.out
}

/// Read the Gotos emitted at arm completion by rustc's MIR builder.
/// The compiler puts the if's exact span on both of those Gotos. For
/// match it copies the arm's last SourceInfo (or uses the closing brace
/// for an empty final block, including the block after a return).
pub(super) fn conditional_joins<'hir>(
    tcx: TyCtxt<'_>, body: &Body<'_>, rows: &super::rows::RowModel,
    exprs: &[&'hir rustc_hir::Expr<'hir>], checked: &BTreeSet<BasicBlock>,
    bindings: &super::BodyBindings, switches: &[SwitchExit],
) -> Vec<(HirId, Location)> {
    let mut gotos = BTreeMap::<_, BTreeSet<_>>::new();
    for data in body.basic_blocks.iter() {
        let term = data.terminator();
        if let TerminatorKind::Goto { target } = term.kind {
            if !data.is_cleanup {
                gotos.entry(term.source_info.span).or_default().insert(target);
            }
        }
    }
    let mut spans = BTreeMap::<_, usize>::new();
    for e in exprs {
        *spans.entry(e.span).or_default() += 1;
    }
    let mut joins = Vec::new();
    for expr in exprs {
        let target = match expr.kind {
            ExprKind::If(..) | ExprKind::Block(_, Some(_)) if spans[&expr.span] == 1 => {
                let targets = gotos.get(&expr.span);
                targets.and_then(|targets| (targets.len() == 1).then(|| *targets.first().unwrap()))
            }
            ExprKind::Match(_, arms, rustc_hir::MatchSource::Normal) => {
                let brace = expr.span.with_lo(expr.span.hi() - rustc_span::BytePos(1));
                let enclosing = enclosing_arms(tcx, expr.hir_id, false);
                let bound_locals: Vec<BTreeSet<_>> = arms.iter().map(|arm| {
                    let mut locals = BTreeSet::new();
                    arm.pat.each_binding_or_first(&mut |_, id, _, _| {
                        locals.extend(bindings.declarations.get(&id).copied());
                    });
                    locals
                }).collect();
                let departs = if crate::text_oracle::v2::enabled() { departures(tcx, expr) } else { BTreeSet::new() };
                let mut candidates = body.basic_blocks.indices().filter(|&target| {
                    let preds = crate::facts::graph::incoming(body, target);
                    if preds.is_empty() || !checked.contains(&target) { return false; }
                    // Arms that all `return` meet in the cleanup they share,
                    // which ends the match's result temporary too.
                    if preds.iter().all(|&p| departs.contains(&body[p].terminator().source_info.span)) { return false; }
                    let destination = body.source_info(target.start_location()).span;
                    if arms.iter().any(|arm| arm.span.contains(destination.source_callsite())) { return false; }
                    let mut picked = BTreeSet::new();
                    let mut empty = 0;
                    let mut shared = false;
                    let completes_match = preds.iter().all(|&p| {
                        let data = &body[p];
                        let term = data.terminator();
                        let at = body.terminator_loc(p);
                        let from_arm = |source: rustc_span::Span| {
                            arms.iter().position(|arm| arm.span.source_callsite().contains(source.source_callsite()))
                        };
                        // SimplifyCfg can fold the arm's empty Goto block
                        // into the successful edge of its final call.
                        if matches!(term.kind, TerminatorKind::Call { target: Some(to), .. } if to == target) {
                            return from_arm(term.source_info.span).is_some_and(|i| picked.insert(i));
                        }
                        if !matches!(term.kind, TerminatorKind::Goto { target: to } if to == target) {
                            return false;
                        }
                        // SimplifyCfg can send the match arms and an
                        // enclosing conditional's other arm to one block.
                        // The latter's completion Goto skips this match.
                        if enclosing.iter().any(|arm| tcx.hir_span(arm.branch) == term.source_info.span) {
                            shared = true;
                            return true;
                        }
                        if data.statements.is_empty() && term.source_info.span == brace {
                            empty += 1;
                            return true;
                        }
                        if rows.exit_only.contains(&at) || rows.early_exit.contains_key(&at) {
                            return false;
                        }
                        let Some(last) = data.statements.last() else { return false; };
                        if last.source_info.span != term.source_info.span
                            && !from_arm(term.source_info.span).is_some_and(|i| matches!(arms[i].body.kind, ExprKind::Loop(..)))
                        { return false; }
                        let local = match last.kind {
                            StatementKind::StorageDead(local) => Some(local),
                            _ => None,
                        };
                        let direct = from_arm(last.source_info.span).or_else(|| {
                            let local = local?;
                            bound_locals.iter().position(|locals| locals.contains(&local))
                                .or_else(|| from_arm(body.local_decls[local].source_info.span))
                        });
                        let traced = || {
                            // An arm can end with generated storage cleanup.
                            // Walk its MIR predecessors to a compiler arm
                            // scope or an edge committing to the same arm.
                            let mut work = vec![p];
                            let mut seen = BTreeSet::new();
                            let mut found = None;
                            while let Some(bb) = work.pop() {
                                if !seen.insert(bb) { continue; }
                                let loc = body.terminator_loc(bb);
                                let scope = body.location_to_hir_id(loc);
                                let arm = enclosing_arms(tcx, scope, false).into_iter()
                                    .find(|a| a.branch == expr.hir_id)
                                    .or_else(|| candidate(tcx, body, loc).filter(|a| a.branch == expr.hir_id));
                                if let Some(arm) = arm {
                                    if found.replace(arm.index).is_some_and(|i| i != arm.index) { return None; }
                                    continue;
                                }
                                let source = body.source_info(loc).span.source_callsite();
                                if !expr.span.contains(source) || bb == rustc_middle::mir::START_BLOCK { return None; }
                                for pred in super::rows::real_predecessors(body, bb) {
                                    let edge = SwitchEdge { switch: body.terminator_loc(pred), successor: bb };
                                    if let Some(arm) = entered(switches, edge).filter(|a| a.branch == expr.hir_id) {
                                        if found.replace(arm.index).is_some_and(|i| i != arm.index) { return None; }
                                    } else {
                                        work.push(pred);
                                    }
                                }
                            }
                            found
                        };
                        direct.or_else(traced).is_some_and(|i| picked.insert(i))
                    });
                    completes_match && (picked.len() > 1
                        || !shared && (empty > 0 || picked.len() == arms.len() || destination == brace))
                });
                candidates.next().filter(|_| candidates.next().is_none())
            }
            _ => None,
        };
        // SimplifyCfg absorbs a join with one predecessor into that
        // predecessor. For a statement-valued conditional, MIR still
        // ends the storage of its result temporary at the closing brace.
        // The same temporary can also go dead on a returning edge.
        let boundary = target.map(BasicBlock::start_location).or_else(|| {
            let ExprKind::Match(scrutinee, _, rustc_hir::MatchSource::Normal) = expr.kind else { return None; };
            let brace = expr.span.with_lo(expr.span.hi() - rustc_span::BytePos(1));
            let mut drops = body.basic_blocks.iter_enumerated().filter_map(|(block, data)| {
                let term = data.terminator();
                let TerminatorKind::Drop { place, .. } = term.kind else { return None; };
                let at = body.terminator_loc(block);
                (checked.contains(&block) && term.source_info.span == brace
                    && !rows.exit_only.contains(&at) && !rows.early_exit.contains_key(&at)
                    && place.as_local().is_some_and(|l| body.local_decls[l].source_info.span == scrutinee.span))
                    .then_some(at)
            });
            drops.next().filter(|_| drops.next().is_none())
        }).or_else(|| {
            if !matches!(expr.kind, ExprKind::If(..) | ExprKind::Match(_, _, rustc_hir::MatchSource::Normal)) {
                return None;
            }
            let brace = expr.span.with_lo(expr.span.hi() - rustc_span::BytePos(1));
            let mut candidates = body.basic_blocks.iter_enumerated().filter(|(bb, _)| checked.contains(bb))
                .flat_map(|(block, data)| data.statements.iter().enumerate().filter_map(move |(statement_index, st)| {
                    let at = Location { block, statement_index };
                    if matches!(expr.kind, ExprKind::If(_, _, None)) {
                        return (st.source_info.span == expr.span.shrink_to_hi()
                            && matches!(&st.kind, StatementKind::Assign(a) if matches!(&a.1,
                                rustc_middle::mir::Rvalue::Use(Operand::Constant(c)) if c.const_.ty().is_unit())))
                            .then(|| at.successor_within_block());
                    }
                    let StatementKind::StorageDead(local) = st.kind else { return None; };
                    (statement_index > 0
                        && body.local_decls[local].source_info.span == expr.span
                        && st.source_info.span == brace
                        && !rows.exit_only.contains(&at)
                        && !rows.early_exit.contains_key(&at))
                        .then_some(at)
                }));
            candidates.next().filter(|_| candidates.next().is_none())
        }).or_else(|| {
            // MIR can fold the join into the only arm that completes the
            // if. The actual condition operand then goes dead immediately
            // after a write that completes that arm's value.
            let ExprKind::If(cond, then, Some(els)) = expr.kind else { return None; };
            let tests: BTreeSet<_> = switches.iter().filter(|exit| exit.branch == Some(expr.hir_id))
                .map(|exit| exit.edge.switch).collect();
            let test = tests.first().filter(|_| tests.len() == 1)?;
            let TerminatorKind::SwitchInt { discr: Operand::Move(place), .. } =
                &body[test.block].terminator().kind else { return None; };
            let condition = place.as_local()?;
            let decl = &body.local_decls[condition];
            if decl.is_user_variable() || !decl.ty.is_bool() || decl.source_info.span != cond.span {
                return None;
            }
            let brace = expr.span.with_lo(expr.span.hi() - rustc_span::BytePos(1));
            let mut candidates = body.basic_blocks.iter_enumerated().filter(|(block, _)| checked.contains(block))
                .flat_map(|(block, data)| data.statements.windows(2).enumerate().filter_map(move |(index, pair)| {
                    let [completion, storage] = pair else { return None; };
                    let at = Location { block, statement_index: index + 1 };
                    (matches!(completion.kind, StatementKind::Assign(_))
                        && (completion.source_info.span == then.span || completion.source_info.span == els.span)
                        && matches!(storage.kind, StatementKind::StorageDead(local) if local == condition)
                        && storage.source_info.span == brace
                        && !rows.exit_only.contains(&at) && !rows.early_exit.contains_key(&at))
                        .then_some(at)
                }));
            candidates.next().filter(|_| candidates.next().is_none())
        }).or_else(|| {
            // A replacement may be the first effect after a folded RHS join.
            if !matches!(expr.kind, ExprKind::If(..) | ExprKind::Match(_, _, rustc_hir::MatchSource::Normal)) { return None; }
            let mut drops = body.basic_blocks.iter_enumerated().filter_map(|(block, data)| {
                let TerminatorKind::Drop { place, target, .. } = data.terminator().kind else { return None; };
                let StatementKind::Assign(a) = &body[target].statements.first()?.kind else { return None; };
                let rustc_middle::mir::Rvalue::Use(Operand::Move(result)) = a.1 else { return None; };
                (checked.contains(&block) && a.0 == place && result.as_local()
                    .is_some_and(|l| body.local_decls[l].source_info.span == expr.span))
                    .then(|| body.terminator_loc(block))
            });
            drops.next().filter(|_| drops.next().is_none())
        }).or_else(|| {
            // A conditional initializing a simple binding can have its
            // only completed arm merged into the caller's block. Rustc
            // still emits the initializer's FakeRead of that exact local.
            let Node::LetStmt(stmt) = tcx.hir_node(tcx.parent_hir_id(expr.hir_id)) else { return None; };
            if stmt.init.map(|e| e.hir_id) != Some(expr.hir_id) { return None; }
            let rustc_hir::PatKind::Binding(_, decl, _, None) = stmt.pat.kind else { return None; };
            let &local = bindings.declarations.get(&decl)?;
            let mut reads = body.basic_blocks.iter_enumerated().filter(|(bb, _)| checked.contains(bb))
                .flat_map(|(block, data)| data.statements.iter().enumerate().filter_map(move |(statement_index, st)| {
                    let StatementKind::FakeRead(read) = &st.kind else { return None; };
                    (matches!(read.0, rustc_middle::mir::FakeReadCause::ForLet(_))
                        && read.1.as_local() == Some(local)).then_some(Location { block, statement_index })
                }));
            reads.next().filter(|_| reads.next().is_none())
        });
        if let Some(at) = boundary { joins.push((expr.hir_id, at)); }
    }
    // MIR completes a lazy boolean expression by jumping to a common
    // successor from both the right operand and the bypass. Require the
    // completion jumps themselves to carry the same expression's SourceInfo.
    for (&span, targets) in &gotos {
        let Some(&target) = targets.first().filter(|_| targets.len() == 1) else { continue };
        if !checked.contains(&target) { continue; }
        let predecessors = real_predecessors(body, target);
        if predecessors.len() < 2 { continue; }
        let completion = |&pred: &BasicBlock| {
            let term = body[pred].terminator();
            if term.source_info.span != span || !matches!(term.kind, TerminatorKind::Goto { target: to } if to == target) {
                return None;
            }
            // Both normal routes must have produced the same boolean result.
            let write = body[pred].statements.iter().rev().find(|st| !matches!(st.kind, StatementKind::StorageDead(_)))?;
            let StatementKind::Assign(assignment) = &write.kind else { return None };
            let result = assignment.0.as_local()?;
            body.local_decls[result].ty.is_bool().then_some(result)
        };
        let mut results = predecessors.iter().map(completion);
        let Some(result) = results.next().flatten() else { continue };
        if !results.all(|other| other == Some(result)) { continue; }
        let scope = body.location_to_hir_id(body.terminator_loc(*predecessors.first().unwrap()));
        if let Some(id) = std::iter::once((scope, tcx.hir_node(scope))).chain(tcx.hir_parent_iter(scope))
            .find_map(|(id, node)| match node {
                Node::Expr(expr) if expr.span == span && matches!(expr.kind,
                    ExprKind::Binary(op, ..) if matches!(op.node, rustc_hir::BinOpKind::And | rustc_hir::BinOpKind::Or)) => Some(id),
                _ => None,
            })
        {
            joins.push((id, target.start_location()));
        }
    }
    // The successful path of a let-else reaches the pattern stores.
    // When all of its bindings are made in one MIR block, read the
    // boundary immediately after its last such store. The builder uses
    // the binding's pattern span as the SourceInfo of its initial store.
    let by_let = switches.iter().filter_map(|exit| {
        let branch = exit.branch?;
        matches!(tcx.hir_node(branch), Node::LetStmt(stmt) if stmt.els.is_some()).then_some(branch)
    }).collect::<rustc_data_structures::fx::FxIndexSet<_>>();
    for id in by_let {
        let Node::LetStmt(stmt) = tcx.hir_node(id) else { continue; };
        let mut locals = BTreeSet::new();
        let mut binds = false;
        stmt.pat.each_binding_or_first(&mut |_, decl, _, _| {
            binds = true;
            locals.extend(bindings.declarations.get(&decl).copied());
        });
        if !binds {
            // With no pattern stores, rustc can send the successful
            // candidate straight into the continuation. Read its
            // real successor before the next statement has any effect.
            let mut continuations = switches.iter().filter_map(|exit| {
                if exit.branch != Some(id) || exit.arm != Some(1) { return None; }
                let block = exit.edge.successor;
                let TerminatorKind::FalseEdge { real_target, .. } = body[block].terminator().kind else {
                    return None;
                };
                let arm = candidate(tcx, body, body.terminator_loc(block))?;
                (arm == (SourceArm { branch: id, index: 1 }) && checked.contains(&real_target)
                    && crate::facts::graph::incoming(body, real_target) == [block])
                    .then_some(real_target.start_location())
            });
            if let Some(at) = continuations.next().filter(|_| continuations.next().is_none()) {
                joins.push((id, at));
            }
            continue;
        }
        if locals.is_empty() { continue; }
        let mut writes = BTreeMap::new();
        for (block, data) in body.basic_blocks.iter_enumerated().filter(|(bb, _)| checked.contains(bb)) {
            for (statement_index, st) in data.statements.iter().enumerate() {
                if let StatementKind::Assign(a) = &st.kind {
                    if let Some(local) = a.0.as_local().filter(|l| locals.contains(l)
                        && stmt.pat.span.contains(st.source_info.span))
                    {
                        writes.entry(local).or_insert_with(Vec::new).push(Location { block, statement_index });
                    }
                }
            }
        }
        let Some(stores) = locals.iter().map(|local| match writes.get(local)?.as_slice() {
            [at] => Some(*at),
            _ => None,
        }).collect::<Option<Vec<_>>>() else { continue; };
        let Some(&last) = stores.iter().max() else { continue; };
        if stores.iter().all(|at| at.block == last.block) {
            joins.push((id, last.successor_within_block()));
        }
    }
    joins
}

pub(super) fn switch_exits<'tcx>(tcx: TyCtxt<'tcx>, body: &Body<'tcx>, bindings: &super::BodyBindings) -> Vec<SwitchExit> {
    let mut exits = Vec::new();
    let mut scopes = Default::default();
    for (bb, data) in body.basic_blocks.iter_enumerated() {
        if data.is_cleanup {
            continue;
        }
        let TerminatorKind::SwitchInt { discr, targets } = &data.terminator().kind else { continue };
        let switch = body.terminator_loc(bb);
        let test = decision(tcx, body, switch);
        let tested_pattern = test.as_ref().and_then(|d| tested_pattern(tcx, body, switch, discr, d.owner));
        let real: BTreeSet<_> = real_successor_blocks(body, bb).into_iter().collect();
        for successor in real {
            let arm = test.as_ref().and_then(|d| {
                if d.direct_bool && discr.ty(&body.local_decls, tcx).is_bool() {
                    let t = targets.target_for_value(1);
                    let f = targets.target_for_value(0);
                    if t != f {
                        return Some(usize::from(successor == f));
                    }
                }
                entered_arm(tcx, body, d.owner, successor, bindings, &mut scopes)
            });
            exits.push(SwitchExit { edge: SwitchEdge { switch, successor }, branch: test.as_ref().map(|d| enclosing_while(tcx, d.owner).unwrap_or(d.owner)), tested_pattern, arm });
        }
    }
    exits
}

/// The target's instructions belong to an arm if every real incoming
/// edge commits to that same arm (including a shared short-circuit exit).
pub(super) fn common_entry(
    tcx: TyCtxt<'_>, exits: &[SwitchExit], body: &Body<'_>, target: BasicBlock,
    incoming: &BTreeSet<BasicBlock>,
) -> Option<SourceArm> {
    let mut work: Vec<_> = incoming.iter().map(|&bb| (bb, target)).collect();
    let mut seen = BTreeSet::new();
    let mut committed = None;
    while let Some((bb, to)) = work.pop() {
        if !seen.insert((bb, to)) { continue; }
        let term = body.terminator_loc(bb);
        let selected = candidate(tcx, body, term).filter(|_| matches!(
            body[bb].terminator().kind, TerminatorKind::FalseEdge { real_target, .. } if real_target == to
        ));
        if let Some(arm) = selected.or_else(|| entered(exits, SwitchEdge { switch: term, successor: to })) {
            if committed.replace(arm).is_some_and(|a| a != arm) { return None; }
        } else {
            // A failed guard can pass through StorageDead and a FalseEdge
            // before joining the pattern failure at the wildcard.
            if !matches!(body[bb].terminator().kind, TerminatorKind::Goto { .. } | TerminatorKind::FalseEdge { .. })
                || body.basic_blocks.dominators().dominates(to, bb) { return None; }
            let preds = super::rows::real_predecessors(body, bb);
            if preds.is_empty() { return None; }
            work.extend(preds.into_iter().map(|p| (p, bb)));
        }
    }
    committed
}

pub(super) fn entered(exits: &[SwitchExit], key: SwitchEdge) -> Option<SourceArm> {
    let e = &exits[exits.binary_search_by_key(&key, |e| e.edge).ok()?];
    Some(SourceArm { branch: e.branch?, index: e.arm? })
}

/// Walk an executable join input backwards to its selected arm. Cleanup
/// can be outside the arm's source scope, and multiple paths can share it.
/// All of the paths reaching this input must agree. Stop at this branch's
/// continuation so a loop cannot reuse the choice from an older iteration.
pub(super) fn join_input_arm(
    tcx: TyCtxt<'_>, body: &Body<'_>, runtime: &Body<'_>, executed: &BTreeSet<BasicBlock>,
    switches: &[SwitchExit], original: impl Fn(Location) -> Location,
    branch: HirId, join: Location, from: Location,
) -> Option<usize> {
    let mut work = vec![(from, join)];
    let mut seen = BTreeSet::new();
    let mut selected = None;
    while let Some((at, next)) = work.pop() {
        if !seen.insert((at, next)) { continue; }
        let loc = original(at);
        if loc == join { return None; }
        let choose = |arm: &SourceArm| arm.branch == branch;
        let on_edge = (at == runtime.terminator_loc(at.block)).then(|| {
            let to = original(next).block;
            entered(switches, SwitchEdge { switch: loc, successor: to }).or_else(|| {
                matches!(body[loc.block].terminator().kind, TerminatorKind::FalseEdge { real_target, .. }
                    if real_target == to).then(|| candidate(tcx, body, loc)).flatten()
            })
        }).flatten().filter(choose);
        let source = body.location_to_hir_id(loc);
        if let Some(arm) = on_edge.or_else(|| enclosing_arms(tcx, source, false).into_iter().find(choose)) {
            if selected.replace(arm.index).is_some_and(|previous| previous != arm.index) { return None; }
        } else if loc.statement_index > 0 {
            work.push((Location { statement_index: at.statement_index - 1, ..at }, at));
        } else {
            let previous = real_predecessors(runtime, at.block);
            let mut previous = previous.into_iter().filter(|bb| executed.contains(bb)).peekable();
            if previous.peek().is_none() { return None; }
            work.extend(previous.map(|bb| (runtime.terminator_loc(bb), at)));
        }
    }
    selected
}

impl super::BodyFacts {
    /// Arm entries that every execution of a block passes, in execution
    /// order. Unlike a layout leg, this also covers a reborrow or call
    /// whose return-place store has no observation of its own. A shared
    /// successor alone does not prove which predecessor was taken.
    pub(crate) fn required_arms(&self, body: &Body<'_>) -> BTreeMap<BasicBlock, Vec<SourceArm>> {
        let dom = body.basic_blocks.dominators();
        let mut entries = BTreeMap::new();
        for exit in &self.switches {
            let (Some(branch), Some(index)) = (exit.branch, exit.arm) else { continue };
            let target = exit.edge.successor;
            if real_predecessors(body, target) == BTreeSet::from([exit.edge.switch.block]) {
                entries.insert(target, SourceArm { branch, index });
            }
        }
        let mut paths = BTreeMap::new();
        for block in body.basic_blocks.indices() {
            if body[block].is_cleanup || !dom.is_reachable(block) { continue; }
            let mut path = Vec::new();
            let mut next = Some(block);
            while let Some(bb) = next {
                if let Some(arm) = entries.get(&bb) { path.push(*arm); }
                next = dom.immediate_dominator(bb);
            }
            if !path.is_empty() {
                path.reverse();
                paths.insert(block, path);
            }
        }
        paths
    }

    /// The branch that this particular successor commits to. No arm is
    /// selected when the successor must still evaluate a guard.
    pub(crate) fn entered(&self, at: Location, to: Option<Location>) -> Option<SourceArm> {
        let to = to?;
        if to.statement_index != 0 {
            return None;
        }
        let key = SwitchEdge { switch: at, successor: to.block };
        entered(&self.switches, key)
    }
}

/// A loop head is the FalseUnwind inserted by MIR building. The edge from
/// before the loop need not be a predecessor (the head can be START_BLOCK).
pub(super) struct LoopBoundary {
    pub id: HirId,
    pub head: Location,
    pub entries: Vec<Location>,
    pub backedges: Vec<Location>,
    pub exits: Vec<LoopExit>,
}

#[derive(Clone, PartialEq, Eq)]
pub(super) struct LoopExit {
    pub jump: HirId,
    pub exhaustion: bool,
    /// Incoming edge, before any shared drop chain.
    pub from: Location,
    pub to: Location,
    /// The edge into the continuation, after loop-scope cleanup.
    pub last: Location,
    pub continuation: Location,
    /// Locals whose storage ends after the incoming edge, if all shared
    /// cleanup is storage bookkeeping.
    pub shared_storage_ends: Option<BTreeSet<Local>>,
    /// The final store or call supplying this break's result.
    pub result: Option<Location>,
}

pub(super) fn loop_boundaries(tcx: TyCtxt<'_>, body: &Body<'_>, checked: &BTreeSet<BasicBlock>) -> Vec<LoopBoundary> {
    use rustc_hir::intravisit::{self, Visitor};
    use rustc_span::{DesugaringKind, Span};

    #[derive(Default)]
    struct Constructs {
        loops: BTreeMap<Span, Option<HirId>>,
        jumps: FxIndexMap<HirId, (HirId, bool)>,
        anchors: BTreeMap<Span, Option<HirId>>,
        // Compiler spans of control transfers that can interrupt a break
        // operand. The MIR lint root can be outside the operand.
        transfers: Vec<(Span, HirId)>,
    }

    impl<'hir> Visitor<'hir> for Constructs {
        fn visit_expr(&mut self, expr: &'hir rustc_hir::Expr<'hir>) {
            match expr.kind {
                ExprKind::Loop(..) => {
                    self.loops.entry(expr.span).and_modify(|id| *id = None).or_insert(Some(expr.hir_id));
                }
                ExprKind::Break(dest, value) => {
                    self.transfers.push((expr.span, expr.hir_id));
                    if let Ok(target) = dest.target_id {
                        let exhaustion = matches!(expr.span.desugaring_kind(),
                            Some(DesugaringKind::ForLoop | DesugaringKind::WhileLoop));
                        self.jumps.insert(expr.hir_id, (target, exhaustion));
                        for span in std::iter::once(expr.span).chain(value.map(|v| v.span)) {
                            self.anchors.entry(span).and_modify(|id| {
                                if *id != Some(expr.hir_id) { *id = None; }
                            }).or_insert(Some(expr.hir_id));
                        }
                    }
                }
                ExprKind::Ret(_) | ExprKind::Continue(_) | ExprKind::Become(_) => {
                    self.transfers.push((expr.span, expr.hir_id));
                }
                _ => {}
            }
            intravisit::walk_expr(self, expr);
        }
    }

    let mut constructs = Constructs::default();
    constructs.visit_body(tcx.hir_body_owned_by(body.source.def_id().expect_local()));
    if constructs.loops.is_empty() { return Vec::new(); }

    let interrupted = |jump, span| {
        let outer = tcx.hir_span(jump);
        constructs.transfers.iter().any(|&(inner, other)| other != jump
            && outer.contains(inner) && inner.contains(span))
    };
    let mut anchors = FxIndexMap::<HirId, BTreeSet<Location>>::default();
    for (bb, data) in body.basic_blocks.iter_enumerated().filter(|(_, data)| !data.is_cleanup) {
        for (index, info) in data.statements.iter().enumerate().filter_map(|(i, s)|
            matches!(s.kind, StatementKind::Assign(_)).then_some((i, s.source_info)))
            .chain(matches!(data.terminator().kind, TerminatorKind::Goto { .. } | TerminatorKind::Call { .. })
                .then(|| (data.statements.len(), data.terminator().source_info)))
        {
            let at = Location { block: bb, statement_index: index };
            let id = body.location_to_hir_id(at);
            // The assignment of the break value has that value's span.
            // The Goto has the break's span unless a drop chain intervenes.
            let jump = constructs.anchors.get(&info.span).copied().flatten()
                .or_else(|| std::iter::once(id).chain(tcx.hir_parent_id_iter(id))
                    .find(|id| constructs.jumps.contains_key(id)));
            if let Some(jump) = jump.filter(|&jump| !interrupted(jump, info.span)) {
                anchors.entry(jump).or_default().insert(at);
            }
        }
    }

    let doms = body.basic_blocks.dominators();
    body.basic_blocks.iter_enumerated().filter_map(|(head, data)| {
        let term = data.terminator();
        let TerminatorKind::FalseUnwind { .. } = term.kind else { return None; };
        let span = term.source_info.span;
        let id = constructs.loops.get(&span).copied().flatten()?;
        let (backedges, entries) = crate::facts::graph::incoming(body, head).iter().copied()
            .filter(|bb| checked.contains(bb) && !body[*bb].is_cleanup)
            .map(|bb| body.terminator_loc(bb)).partition(|p| doms.dominates(head, p.block));
        let mut exits = Vec::new();
        for (&jump, &(_, exhaustion)) in constructs.jumps.iter().filter(|(_, (target, _))| *target == id) {
            let Some(sites) = anchors.get(&jump) else { continue; };
            for &site in sites {
                if !checked.contains(&site.block) || !doms.dominates(head, site.block) { continue; }
                if let Some(exit) = loop_exit(body, head, site, sites, span, jump, exhaustion, |span| interrupted(jump, span)) {
                    exits.push(exit);
                }
            }
        }
        exits.sort_unstable_by_key(|e| (e.from, e.to, e.jump.local_id, e.last, e.continuation, e.result));
        exits.dedup();
        Some(LoopBoundary { id, head: body.terminator_loc(head), entries, backedges, exits })
    }).collect()
}

/// Walk the normal jump and its scope cleanup to the first instruction
/// after this exit. SimplifyCfg can fold the continuation into the last
/// cleanup block. Keep the incoming edge and the last location after
/// loop-scope cleanup for their respective snapshots.
fn loop_exit(
    body: &Body<'_>, head: BasicBlock, anchor: Location, anchors: &BTreeSet<Location>, span: rustc_span::Span,
    jump: HirId, exhaustion: bool, interrupted: impl Fn(rustc_span::Span) -> bool,
) -> Option<LoopExit> {
    let mut from = anchor;
    let mut incoming = None;
    let mut result = None;
    let mut seen = BTreeSet::new();
    let mut shared_storage_ends = Some(BTreeSet::new());
    while seen.insert(from) {
        if interrupted(body.source_info(from).span) { return None; }
        let data = &body[from.block];
        let next = if let Some(stmt) = data.statements.get(from.statement_index) {
            let cleanup = matches!(stmt.kind, StatementKind::StorageDead(_))
                && span.contains(stmt.source_info.span);
            if !cleanup {
                if !anchors.contains(&from) { return None; }
                result = Some(from);
            }
            if incoming.is_some() {
                match (&stmt.kind, &mut shared_storage_ends) {
                    (StatementKind::StorageDead(local), Some(ends)) => { ends.insert(*local); }
                    (StatementKind::StorageDead(_), None) => {}
                    _ => shared_storage_ends = None,
                }
            }
            from.successor_within_block()
        } else {
            let term = data.terminator();
            if incoming.is_some() && !matches!(term.kind, TerminatorKind::Goto { .. }) {
                shared_storage_ends = None;
            }
            let target = match term.kind {
                TerminatorKind::Goto { target } if anchors.contains(&from)
                    || term.source_info.span.is_dummy() || span.contains(term.source_info.span) => target,
                TerminatorKind::Drop { target, .. } if span.contains(term.source_info.span) => target,
                TerminatorKind::Call { target: Some(target), .. } if anchors.contains(&from) => {
                    result = Some(from);
                    target
                }
                _ => return None,
            };
            if target == head { return None; }
            if incoming.is_none() && real_predecessors(body, target).len() > 1 {
                incoming = Some((from, target.start_location()));
            }
            target.start_location()
        };
        let info = body.source_info(next);
        if !info.span.is_dummy() && !span.contains(info.span) && !anchors.contains(&next) {
            let (edge_from, to) = incoming.unwrap_or((from, next));
            return Some(LoopExit { jump, exhaustion, from: edge_from, to, last: from, continuation: next, result, shared_storage_ends });
        }
        from = next;
    }
    None
}

/// Joins from completion edges, for conditionals the span patterns above
/// don't recognize (a returning sibling folded by SimplifyCfg, a tail `if`
/// flowing into the return place, an implicit else). A path through an arm
/// first runs code of the arm (a location within its span); its completion
/// edge is where it then reaches the first location outside every arm. A
/// path that meets an early exit (return, break, continue, `?`), unwinds or
/// loops back above the test never completes: that arm diverges. An
/// implicit else completes on its own test edge. The join is the location
/// every non-diverging arm's completion reaches; the blocks the arms ran
/// (and the tests) are the only predecessors whose states it merges.
pub(super) fn completion_joins<'hir>(
    tcx: TyCtxt<'_>, body: &Body<'_>, rows: &super::rows::RowModel, exprs: &[&'hir rustc_hir::Expr<'hir>],
    checked: &BTreeSet<BasicBlock>, switches: &[SwitchExit], found: &[(HirId, Location)],
) -> Vec<(HirId, Location, BTreeSet<BasicBlock>)> {
    let dominators = body.basic_blocks.dominators();
    let span_at = |at: Location| body.source_info(at).span.source_callsite();
    let exits = |at: Location| rows.early_exit.contains_key(&at) || rows.exit_only.contains(&at);
    let mut joins = Vec::new();
    for expr in exprs {
        if found.iter().any(|(id, _)| *id == expr.hir_id) { continue; }
        let (arm_spans, implicit_else): (Vec<rustc_span::Span>, bool) = match expr.kind {
            ExprKind::If(_, then, els) =>
                (std::iter::once(then.span).chain(els.map(|e| e.span)).collect(), els.is_none()),
            ExprKind::Match(_, arms, rustc_hir::MatchSource::Normal) => (arms.iter().map(|arm| arm.span).collect(), false),
            _ => continue,
        };
        // An arm whose value has type `!` (return, break, continue, a
        // diverging call) never completes the conditional.
        let typeck = tcx.typeck(expr.hir_id.owner.def_id);
        let arm_bodies: Vec<&rustc_hir::Expr<'_>> = match expr.kind {
            ExprKind::If(_, then, els) => std::iter::once(then).chain(els).collect(),
            ExprKind::Match(_, arms, _) => arms.iter().map(|arm| arm.body).collect(),
            _ => Vec::new(),
        };
        let diverges = |arm: Option<usize>| arm.and_then(|i| arm_bodies.get(i))
            .is_some_and(|body| typeck.expr_ty_opt(body).is_some_and(|ty| ty.is_never()));
        let in_arm = |at: Location| arm_spans.iter().any(|span| span.contains(span_at(at)));
        let mut entries = BTreeMap::<Option<usize>, BTreeSet<BasicBlock>>::new();
        let mut tests = BTreeSet::new();
        for exit in switches.iter().filter(|exit| exit.branch == Some(expr.hir_id)) {
            entries.entry(exit.arm).or_default().insert(exit.edge.successor);
            tests.insert(exit.edge.switch.block);
        }
        if entries.is_empty() { continue; }
        let above_test = |bb: BasicBlock| tests.iter().any(|&test| dominators.dominates(bb, test));
        // Code that the entries of two arms reach is on neither: the arms
        // have met there. An `if` ends its condition's storage on its
        // closing brace, which is written inside its last arm's block. (An
        // entry that commits to no arm, a guard's test, reaches several.)
        let mut met = BTreeSet::new();
        let mut reached = BTreeSet::new();
        for starts in entries.iter().filter(|(arm, _)| arm.is_some() && crate::text_oracle::v2::enabled()).map(|(_, starts)| starts) {
            let mut seen = BTreeSet::new();
            let mut work: Vec<BasicBlock> = starts.iter().copied().collect();
            while let Some(bb) = work.pop() {
                if !checked.contains(&bb) || body.basic_blocks[bb].is_cleanup || above_test(bb) || !seen.insert(bb) { continue; }
                work.extend(super::rows::real_successor_blocks(body, bb));
            }
            met.extend(seen.intersection(&reached).copied().collect::<Vec<_>>());
            reached.extend(seen);
        }
        let mut completions: Vec<BTreeSet<Location>> = Vec::new();
        let mut ran = BTreeSet::new();
        for (&arm, starts) in &entries {
            if diverges(arm) { continue; }
            let mut completed = BTreeSet::new();
            let mut work: Vec<(BasicBlock, bool)> = starts.iter().map(|&bb| (bb, false)).collect();
            let mut seen = BTreeSet::new();
            // An implicit else runs no arm code: its test edge completes it.
            if implicit_else && starts.iter().all(|&bb| !in_arm(bb.start_location())) {
                let mut reached = starts.iter().map(|bb| bb.start_location()).filter(|&at| !exits(at)).peekable();
                if reached.peek().is_some() {
                    completions.push(reached.collect());
                    continue;
                }
            }
            while let Some((bb, entered)) = work.pop() {
                if !seen.insert((bb, entered)) || !checked.contains(&bb) || body.basic_blocks[bb].is_cleanup
                    || above_test(bb) { continue; }
                let data = &body.basic_blocks[bb];
                let mut entered = entered;
                let mut ended = false;
                for statement_index in 0..=data.statements.len() {
                    let at = Location { block: bb, statement_index };
                    if exits(at) { ended = true; break; }
                    if in_arm(at) && !met.contains(&bb) {
                        entered = true;
                    } else if entered {
                        // A completion jump carries no effect: the edge
                        // completes at its target.
                        let mut at = at;
                        let mut hops = BTreeSet::new();
                        while let Some(TerminatorKind::Goto { target }) = (at == body.terminator_loc(at.block))
                            .then(|| body[at.block].terminator().kind.clone())
                        {
                            if !hops.insert(target) || exits(target.start_location()) { break; }
                            ran.insert(at.block);
                            at = target.start_location();
                        }
                        completed.insert(at);
                        ended = true;
                        break;
                    }
                }
                ran.insert(bb);
                if !ended {
                    work.extend(super::rows::real_successor_blocks(body, bb).into_iter().map(|next| (next, entered)));
                }
            }
            completions.push(completed);
        }
        let live: Vec<_> = completions.iter().filter(|set| !set.is_empty()).collect();
        let Some((first, rest)) = live.split_first() else { continue };
        let mut common = first.iter().copied().filter(|at| rest.iter().all(|set| set.contains(at)));
        let Some(join) = common.next().filter(|_| common.next().is_none()) else { continue };
        joins.push((expr.hir_id, join, ran));
    }
    joins
}
