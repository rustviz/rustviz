//! One pass per MIR body: NLL `Borrows`, Polonius (naive, once per
//! body), storage liveness, and the init analyses (MaybeInit /
//! MaybeUninit / EverInit) twice: on borrowck's CFG for states, and on
//! the CFG without its imaginary edges for what runs (drop kinds, which
//! events happen). Then read at the row model's locations.

use crate::row_space::RowOf;
use super::direct_holders::{self, DirectHolders, Installation};
mod events;
mod holder_ends;
mod holders;
mod legs_and_rows;
mod loans;
mod polonius;
mod setup;
mod state;
mod temporaries;
pub(crate) use temporaries::{component_dests, ComponentDest};

use super::places::{borrows_part_of, column_projection, place_under, replacement_store, same_place, Capture, Names};
use super::rows::{is_unreachable, real_successor_blocks, RowModel, Rows};
use super::schema::*;
use polonius_engine::{Algorithm, FactTypes, Output};
use rustc_borrowck::consumers::{
    places_conflict, BodyWithBorrowckFacts, BorrowIndex, Borrows, PlaceConflictBias, RustcFacts, TwoPhaseActivation,
};
use rustc_middle::mir::{
    AggregateKind, BasicBlock, Body, BorrowKind, Local, Location, MutBorrowKind, Operand, Place, ProjectionElem, Rvalue,
    StatementKind, TerminatorKind, UnwindAction, RETURN_PLACE,
};
use rustc_middle::ty::{Ty, TyCtxt, TyKind, TypingEnv};
use rustc_middle::mir::visit::{MutatingUseContext, PlaceContext, Visitor};
use rustc_mir_dataflow::impls::{
    always_storage_live_locals, EverInitializedPlaces, MaybeBorrowedLocals, MaybeInitializedPlaces, MaybeStorageLive,
    MaybeUninitializedPlaces,
};
use rustc_mir_dataflow::move_paths::{LookupResult, MoveData, MovePathIndex};
use rustc_mir_dataflow::{Analysis, ResultsCursor};
use rustc_span::Span;
use rustc_utils::BodyExt;
use std::collections::{BTreeMap, BTreeSet};

type Origin = <RustcFacts as FactTypes>::Origin;
type Point = <RustcFacts as FactTypes>::Point;

#[derive(Clone, Copy)]
enum TempDefinition<'a, 'tcx> {
    Value(&'a Rvalue<'tcx>),
    Box(Place<'tcx>),
    Vec(Place<'tcx>),
    VecBuffer,
}

/// A borrow or raw pointer can let other MIR change a temporary's contents
/// without writing to its move path. A single definition alone then proves
/// nothing about which value its destructor will see.
#[derive(Default)]
struct ExposedTemps(BTreeSet<Local>);

impl<'tcx> Visitor<'tcx> for ExposedTemps {
    fn visit_place(&mut self, place: &Place<'tcx>, context: PlaceContext, _: Location) {
        if context.is_borrow() || context.is_address_of()
            || matches!(context, PlaceContext::MutatingUse(MutatingUseContext::SetDiscriminant
                | MutatingUseContext::AsmOutput | MutatingUseContext::Yield))
        {
            self.0.insert(place.local);
        }
    }
}

fn scope_legs(
    dom: &rustc_data_structures::graph::dominators::Dominators<BasicBlock>,
    entries: &BTreeMap<Span, BTreeSet<BasicBlock>>,
    sites: &[Location],
) -> Vec<Span> {
    entries.iter()
        .filter(|(_, blocks)| sites.iter().all(|site| dom.is_reachable(site.block)
            && blocks.iter().any(|&entry| dom.is_reachable(entry) && dom.dominates(entry, site.block))))
        .map(|(&span, _)| span)
        .collect()
}

#[cfg(test)]
#[test]
fn scope_leg_uses_the_reachable_copy_of_the_boundary() {
    use rustc_middle::mir::{BasicBlockData, BasicBlocks, SourceInfo, Terminator};
    use rustc_span::DUMMY_SP;

    let block = |kind| BasicBlockData::new(Some(Terminator {
        source_info: SourceInfo::outermost(DUMMY_SP),
        kind,
    }), false);
    let [original, arm, copy] = [1, 2, 3].map(BasicBlock::from_usize);
    let blocks = BasicBlocks::new(vec![
        block(TerminatorKind::Goto { target: arm }),
        block(TerminatorKind::Return),
        block(TerminatorKind::Goto { target: copy }),
        block(TerminatorKind::Return),
    ].into_iter().collect());
    assert!(!blocks.dominators().is_reachable(original));
    let entries = BTreeMap::from([(DUMMY_SP, BTreeSet::from([arm]))]);
    assert_eq!(scope_legs(blocks.dominators(), &entries, &[copy.start_location()]), [DUMMY_SP]);
}

struct Cx<'a, 'tcx> {
    tcx: TyCtxt<'tcx>,
    body: &'a Body<'tcx>,
    names: Names<'tcx>,
    rows: RowModel,
    borrow_spelling: super::borrow_spelling::BorrowSpelling<'tcx>,
    r: Rows<'a, 'tcx>,
    /// The call producing each expanded vec! (from a boxed array or a
    /// repeated element). Nested expansions have distinct compiler IDs.
    vec_results: std::collections::HashMap<rustc_span::hygiene::ExpnId, (Location, Place<'tcx>)>,
    /// The blocks that run (`draw_model::running_blocks`): an or-pattern's
    /// alternative after an irrefutable one never does.
    runs: BTreeSet<BasicBlock>,
}

/// Follow a conditional result through ordinary stores and constructors.
/// A replacement drop can precede the store on this same normal path.
fn conditional_result_stores<'tcx>(
    tcx: TyCtxt<'tcx>, body: &Body<'tcx>, at: Location,
    is_source_place: impl Fn(Place<'tcx>) -> bool,
    produced_at_join: impl Fn(Place<'tcx>) -> bool,
) -> Vec<(Place<'tcx>, Location)> {
    let mut bb = at.block;
    let mut seen = BTreeSet::new();
    let mut staged: Vec<Place<'tcx>> = Vec::new();
    let mut overwritten = BTreeSet::new();
    let mut consumed = BTreeSet::new();
    let mut destinations = Vec::new();
    while seen.insert(bb) {
        let start = if bb == at.block { at.statement_index } else { 0 };
        for (index, st) in body[bb].statements.iter().enumerate().skip(start) {
            let StatementKind::Assign(a) = &st.kind else {
                if matches!(st.kind, StatementKind::StorageLive(_) | StatementKind::StorageDead(_)
                    | StatementKind::FakeRead(_) | StatementKind::PlaceMention(_) | StatementKind::Nop) { continue; }
                return destinations;
            };
            let (dest, rhs) = &**a;
            let result_parts = |place: Place<'tcx>| -> Vec<Place<'tcx>> {
                if is_source_place(place) { return vec![]; }
                if staged.contains(&place)
                    || (!overwritten.contains(&place.local) && produced_at_join(place))
                {
                    return vec![place];
                }
                staged.iter().copied().filter(|&part| place_under(part, place)).collect()
            };
            let mut writes = Vec::new();
            let mut moves = Vec::new();
            match rhs {
                Rvalue::Use(Operand::Move(source) | Operand::Copy(source)) => {
                    if matches!(rhs, Rvalue::Use(Operand::Move(_))) {
                        moves.push(*source);
                        consumed.insert(source.local);
                    }
                    for part in result_parts(*source) {
                        writes.push(dest.project_deeper(&part.projection[source.projection.len()..], tcx));
                    }
                }
                Rvalue::Aggregate(kind, operands) => {
                    for (field, operand) in operands.iter_enumerated() {
                        if let Operand::Move(source) = operand {
                            moves.push(*source);
                            consumed.insert(source.local);
                        }
                        let Some(source) = operand.place() else { continue };
                        let parts = result_parts(source);
                        if parts.is_empty() { continue; }
                        let ty = operand.ty(&body.local_decls, tcx);
                        let field = match **kind {
                            AggregateKind::Tuple => tcx.mk_place_field(*dest, field, ty),
                            AggregateKind::Adt(did, ..) if tcx.adt_def(did).is_struct() =>
                                tcx.mk_place_field(*dest, field, ty),
                            AggregateKind::Adt(did, ..) if tcx.adt_def(did).is_enum() => {
                                writes.push(*dest);
                                continue;
                            }
                            _ => continue,
                        };
                        writes.extend(parts.iter().map(|part|
                            field.project_deeper(&part.projection[source.projection.len()..], tcx)));
                    }
                }
                Rvalue::Ref(_, _, place) if place.projection.as_slice() == [ProjectionElem::Deref] => {
                    if result_parts(Place::from(place.local)).contains(&Place::from(place.local)) {
                        writes.push(*dest);
                    }
                }
                Rvalue::Use(Operand::Constant(_)) => {}
                _ => return destinations,
            }
            overwritten.insert(dest.local);
            consumed.remove(&dest.local);
            staged.retain(|place| !place_under(*place, *dest)
                && !place_under(*dest, *place)
                && !moves.iter().any(|&source| place_under(*place, source) || place_under(source, *place)));
            if is_source_place(*dest) {
                let at = Location { block: bb, statement_index: index };
                destinations.extend(writes.into_iter().map(|place| (place, at)));
            } else {
                staged.extend(writes);
            }
        }
        bb = match body[bb].terminator().kind {
            TerminatorKind::Goto { target } if body.basic_blocks.predecessors()[target].as_slice() == [bb] =>
                target,
            TerminatorKind::Drop { place, target, .. } if place.as_local().is_some_and(|local| consumed.contains(&local)) =>
                target,
            TerminatorKind::Drop { place, target, .. } if matches!(
                body[target].statements.first().map(|s| &s.kind),
                Some(StatementKind::Assign(a)) if a.0 == place
            ) => target,
            _ => break,
        };
    }
    destinations
}

/// Use the MIR operand's function-item type, even for a call through a local.
fn manually_drop_take<'tcx>(tcx: TyCtxt<'tcx>, body: &Body<'tcx>, func: &Operand<'tcx>) -> bool {
    let TyKind::FnDef(method, _) = *func.ty(&body.local_decls, tcx).kind() else { return false };
    tcx.item_name(method).as_str() == "take" && tcx.impl_of_assoc(method).is_some_and(|imp| {
        tcx.impl_opt_trait_ref(imp).is_none()
            && tcx.type_of(imp).skip_binder().ty_adt_def().is_some_and(|d| d.is_manually_drop())
    })
}

#[derive(Clone, Copy, Default)]
struct ExtractionPaths {
    taken: bool,
    intact: bool,
}

impl ExtractionPaths {
    const TAKEN: Self = Self { taken: true, intact: false };
    const INTACT: Self = Self { taken: false, intact: true };

    fn join(&mut self, other: Self) -> bool {
        let changed = (other.taken && !self.taken) || (other.intact && !self.intact);
        self.taken |= other.taken;
        self.intact |= other.intact;
        changed
    }
}

struct ManuallyTaken {
    column: String,
    inner: String,
    boundaries: BTreeMap<(Location, bool), ExtractionPaths>,
}

/// Track both possible contents states over the normal MIR CFG. The
/// wrapper's borrowck initialization remains independent of its contents.
fn manually_taken<'tcx>(
    cx: &Cx<'_, 'tcx>, calls: &BTreeSet<Location>,
) -> Vec<ManuallyTaken> {
    let Cx { tcx, body, .. } = *cx;
    let mut takes: Vec<(Place<'tcx>, BTreeSet<Location>)> = Vec::new();
    for &loc in calls {
        let TerminatorKind::Call { args, .. } = &body.basic_blocks[loc.block].terminator().kind else { continue };
        let [arg] = args.as_ref() else { continue };
        let Some(arg) = arg.node.place() else { continue };
        let place = resolve_temp_deref(tcx, body, tcx.mk_place_deref(arg));
        if place.projection.iter().all(|p| matches!(p, ProjectionElem::Field(..))) {
            if let Some((_, sites)) = takes.iter_mut().find(|(p, _)| *p == place) {
                sites.insert(loc);
            } else {
                takes.push((place, BTreeSet::from([loc])));
            }
        }
    }
    takes.into_iter().filter_map(|(place, takes)| {
        let TyKind::Adt(def, args) = *place.ty(&body.local_decls, tcx).ty.kind() else { return None };
        if !def.is_manually_drop() { return None; }
        let column = cx.name(place)?;
        let ty = args.type_at(0);
        let inner = match ty.kind() {
            TyKind::Adt(def, _) => tcx.item_name(def.did()).to_string(),
            TyKind::Closure(..) => "closure".to_owned(),
            TyKind::Ref(..) => "reference".to_owned(),
            TyKind::Tuple(..) if !ty.is_unit() => "tuple".to_owned(),
            TyKind::Array(..) => "array".to_owned(),
            _ if ty.is_primitive() => ty.to_string(),
            _ => "value".to_owned(),
        };
        let writes = |dest: Place<'tcx>| {
            let dest = resolve_write_deref(tcx, body, dest);
            dest.local == place.local && place.projection.starts_with(dest.projection)
        };
        let entry = Location { block: rustc_middle::mir::START_BLOCK, statement_index: 0 };
        let mut boundaries = BTreeMap::from([((entry, false), ExtractionPaths::INTACT)]);
        let mut work = vec![entry];
        while let Some(loc) = work.pop() {
            let data = &body.basic_blocks[loc.block];
            let replaced = if let Some(st) = data.statements.get(loc.statement_index) {
                match &st.kind {
                    StatementKind::Assign(a) => writes(a.0),
                    StatementKind::StorageLive(l) | StatementKind::StorageDead(l) => *l == place.local,
                    _ => false,
                }
            } else if let TerminatorKind::Call { func, args, destination, .. } = &data.terminator().kind {
                writes(*destination) || (matches!(func.ty(&body.local_decls, tcx).kind(), TyKind::FnDef(did, _)
                    if tcx.is_diagnostic_item(rustc_span::sym::ptr_write, *did))
                    && args.first().and_then(|a| a.node.place()).is_some_and(|p| writes(tcx.mk_place_deref(p))))
            } else {
                false
            };
            let after = if replaced {
                ExtractionPaths::INTACT
            } else if takes.contains(&loc) {
                ExtractionPaths::TAKEN
            } else {
                boundaries[&(loc, false)]
            };
            if boundaries.entry((loc, true)).or_default().join(after) {
                for next in cx.r.real_succs(loc) {
                    if boundaries.entry((next, false)).or_default().join(after) {
                        work.push(next);
                    }
                }
            }
        }
        Some(ManuallyTaken { column, inner, boundaries })
    }).collect()
}

/// Walk a shared destructor's suffix back to the continuing inputs. Read
/// after the incoming effect (including a call initializing its destination).
fn continuing_drop_inputs(body: &Body<'_>, local: Local, drop: Location, exits: &BTreeSet<Location>, folded_edges: &BTreeSet<(BasicBlock, BasicBlock)>, runs: &BTreeSet<BasicBlock>,
                         original_blocks: &BTreeMap<BasicBlock, BasicBlock>) -> Vec<Location> {
    let original = |bb: BasicBlock| original_blocks.get(&bb).copied().unwrap_or(bb);
    debug_assert!(!exits.is_empty() || !folded_edges.is_empty());
    let mut work = vec![drop];
    let mut seen = BTreeSet::new();
    let mut inputs = Vec::new();
    while let Some(loc) = work.pop() {
        if !seen.insert(loc) { continue; }
        if loc.statement_index == 0 && loc.block == rustc_middle::mir::START_BLOCK {
            inputs.push(loc);
            continue;
        }
        let preds = if loc.statement_index > 0 {
            vec![Location { statement_index: loc.statement_index - 1, ..loc }]
        } else {
            body.basic_blocks.predecessors()[loc.block].iter()
                .filter(|bb| runs.contains(bb) && !body.basic_blocks[**bb].is_cleanup)
                .map(|&bb| body.terminator_loc(bb)).collect()
        };
        for p in preds {
            if exits.contains(&p) || loc.statement_index == 0 && folded_edges.contains(&(original(p.block), original(loc.block))) { continue; }
            let pass = match body.basic_blocks[p.block].statements.get(p.statement_index) {
                Some(s) => matches!(s.kind, StatementKind::Nop)
                    || matches!(s.kind, StatementKind::StorageDead(l) if l != local),
                None => matches!(body.basic_blocks[p.block].terminator().kind, TerminatorKind::Goto { .. })
                    || matches!(body.basic_blocks[p.block].terminator().kind, TerminatorKind::Drop { place, .. } if place.local != local),
            };
            if pass { work.push(p); } else { inputs.push(p); }
        }
    }
    inputs.sort();
    inputs.dedup();
    inputs
}

/// SimplifyCfg can erase a continue or a return carrying a loop. Follow
/// the resolved arm's real successors until its backedge or return.
fn folded_scope_exits<'tcx>(tcx: TyCtxt<'tcx>, body: &Body<'tcx>, switches: &[SwitchExit],
                          runs: &BTreeSet<BasicBlock>, original: &Body<'tcx>) -> BTreeMap<Location, Vec<(Span, Location, bool, (BasicBlock, BasicBlock))>> {
    use rustc_hir::{Block, Expr, ExprKind, Node, PatKind, StmtKind};
    fn tail<'a>(block: &'a Block<'a>) -> Option<&'a Expr<'a>> {
        block.expr.or_else(|| match block.stmts.last()?.kind {
            StmtKind::Expr(e) | StmtKind::Semi(e) => Some(e),
            _ => None,
        })
    }
    let mut out: BTreeMap<Location, Vec<(Span, Location, bool, (BasicBlock, BasicBlock))>> = BTreeMap::new();
    let dom = body.basic_blocks.dominators();
    // A loop over a range known to be nonempty enters its body from cloned
    // blocks, so its head no longer dominates the body in the runtime CFG.
    // The original MIR still has the loop's shape for finding the back edge.
    let original_dom = original.basic_blocks.dominators();
    let back_edge = |to: BasicBlock, from: BasicBlock| dom.dominates(to, from)
        || to.index() < original.basic_blocks.len() && from.index() < original.basic_blocks.len()
            && original_dom.dominates(to, from);
    for exit in switches {
        let Some(owner) = exit.branch else { continue };
        if !runs.contains(&exit.edge.switch.block) { continue; }
        let arm = match tcx.hir_node(owner) {
            Node::Expr(expr) => match expr.kind {
                ExprKind::If(_, yes, no) => match exit.arm {
                    Some(0) => Some(yes), Some(1) => no, _ => None,
                },
                ExprKind::Match(scrutinee, arms, _) => {
                    // If simplification removed the wildcard arm's only
                    // instruction, the otherwise target of this discriminant
                    // test still selects it when all other arms are identified.
                    let other = || {
                        let (last, rest) = arms.split_last()?;
                        let TerminatorKind::SwitchInt { targets, .. } = &body[exit.edge.switch.block].terminator().kind else { return None };
                        (targets.otherwise() == exit.edge.successor && last.guard.is_none()
                            && matches!(last.pat.kind, PatKind::Wild)
                            && rest.iter().enumerate().all(|(i, a)| a.guard.is_none() && switches.iter().any(|s|
                                s.edge.switch == exit.edge.switch && s.arm == Some(i)))).then_some(rest.len())
                    };
                    let variant_arm = || {
                        let block = &body[exit.edge.switch.block];
                        let TerminatorKind::SwitchInt { discr, targets } = &block.terminator().kind else { return None };
                        let test = discr.place()?;
                        let read = block.statements.iter().rev().find_map(|s| match &s.kind {
                            StatementKind::Assign(a) if a.0 == test => Some(&a.1), _ => None,
                        })?;
                        let Rvalue::Discriminant(place) = read else { return None };
                        let adt = place.ty(&body.local_decls, tcx).ty.ty_adt_def()?;
                        let typeck = tcx.typeck(scrutinee.hir_id.owner);
                        if !adt.is_enum() || typeck.expr_ty(scrutinee).ty_adt_def() != Some(adt) { return None; }
                        let mut selected = None;
                        for (i, arm) in arms.iter().enumerate() {
                            let PatKind::TupleStruct(ref qpath, fields, _) = arm.pat.kind else { return None };
                            if arm.guard.is_some() || !fields.iter().all(|p| matches!(p.kind, PatKind::Wild | PatKind::Binding(_, _, _, None))) { return None; }
                            let variant = adt.variant_of_res(typeck.qpath_res(qpath, arm.pat.hir_id));
                            let index = adt.variant_index_with_id(variant.def_id);
                            if targets.target_for_value(adt.discriminant_for_variant(tcx, index).val) == exit.edge.successor
                                && selected.replace(i).is_some() { return None; }
                        }
                        selected
                    };
                    exit.arm.or_else(other).or_else(variant_arm).and_then(|i| arms.get(i)).map(|a| a.body)
                }
                _ => None,
            },
            Node::LetStmt(stmt) if exit.arm == Some(0) || exit.arm.is_none() &&
                switches.iter().any(|s| s.edge.switch == exit.edge.switch && s.arm == Some(1)) =>
                stmt.els.and_then(tail),
            _ => None,
        };
        let Some(mut expr) = arm else { continue };
        while let ExprKind::Block(b, _) = expr.kind {
            let Some(e) = tail(b) else { break };
            expr = e;
        }
        let (target, returning) = match expr.kind {
            ExprKind::Continue(dest) => match dest.target_id {
                Ok(id) => (tcx.hir_span(id), false), _ => continue,
            },
            ExprKind::Ret(Some(v)) if matches!(v.kind, ExprKind::Loop(..)) => (body.span, true),
            _ => continue,
        };
        let only_entry = body.basic_blocks.predecessors()[exit.edge.successor].iter()
            .all(|p| *p == exit.edge.switch.block || !runs.contains(p));
        let mut sites = Vec::new();
        let mut bb = exit.edge.successor;
        let mut edge = (exit.edge.switch.block, bb);
        let mut input = exit.edge.switch;
        let mut seen = BTreeSet::new();
        while seen.insert(bb) && !body[bb].is_cleanup {
            let data = &body[bb];
            let loc = body.terminator_loc(bb);
            let on_arm = only_entry && dom.dominates(exit.edge.successor, bb);
            for (i, statement) in data.statements.iter().enumerate() {
                if matches!(statement.kind, StatementKind::StorageDead(_)) && target.contains(statement.source_info.span) {
                    let at = Location { block: bb, statement_index: i };
                    sites.push((at, if on_arm { at } else { input }, on_arm, edge));
                }
            }
            if on_arm { input = loc; }
            if matches!(data.terminator().kind, TerminatorKind::Drop { replace: false, .. })
                && target.contains(body.source_info(loc).span) {
                sites.push((loc, input, on_arm, edge));
            }
            let next = real_successor_blocks(body, bb);
            let reached = if returning { matches!(data.terminator().kind, TerminatorKind::Return) }
                else { matches!(next.as_slice(), [to] if back_edge(*to, bb)) };
            if reached {
                for (at, input, exclusive, edge) in sites {
                    out.entry(at).or_default().push((expr.span.source_callsite(), input, exclusive, edge));
                }
                break;
            }
            if let [to] = next.as_slice() {
                if on_arm { edge = (bb, *to); }
                bb = *to;
                continue;
            }
            // A decision before the continue (e.g. reinitializing in
            // both arms) can converge on the same drop. Advance only
            // when all real successors have a common straight-line suffix.
            let arms: Vec<Vec<_>> = next.iter().map(|&start| {
                let mut path = Vec::new();
                let mut at = start;
                while !path.contains(&at) && !back_edge(at, bb) {
                    path.push(at);
                    let edges = real_successor_blocks(body, at);
                    let [to] = edges.as_slice() else { break };
                    at = *to;
                }
                path
            }).collect();
            let Some(join) = arms.first().and_then(|arm| arm.iter().find(|bb| arms.iter().all(|a| a.contains(bb)))) else { break };
            sites.clear();
            bb = *join;
        }
    }
    out
}

/// Tag each original Drop before rustc elaborates its ladder. Original
/// SourceInfo can be shared; child scopes preserve its lint root and
/// distinguish those drops across CFG simplification. Only switches on
/// elaboration-created Booleans count as flag tests. Keep these tests
/// before runtime constant propagation, which can erase constant flags.
fn tested_drop_flags<'tcx>(tcx: TyCtxt<'tcx>, original: &Body<'tcx>) -> BTreeMap<Location, Vec<Place<'tcx>>> {
    let mut body = original.clone();
    let mut owners = BTreeMap::new();
    for (bb, block) in body.basic_blocks.as_mut_preserves_cfg().iter_enumerated_mut() {
        let end = block.terminator_mut();
        if !matches!(end.kind, TerminatorKind::Drop { .. }) { continue; }
        let parent = end.source_info.scope;
        let mut scope = body.source_scopes[parent].clone();
        scope.parent_scope = Some(parent);
        let scope = body.source_scopes.push(scope);
        end.source_info.scope = scope;
        owners.insert(scope.index(), original.terminator_loc(bb));
    }
    rustc_mir_transform::run_analysis_to_runtime_passes(tcx, &mut body);
    // Open Box drops lower their dereference through a fresh pointer
    // temporary. Resolve it back to the Box projection that supplied it.
    let mut pointers = BTreeMap::new();
    for block in body.basic_blocks.iter() {
        for stmt in &block.statements {
            let StatementKind::Assign(a) = &stmt.kind else { continue };
            let Rvalue::Cast(rustc_middle::mir::CastKind::Transmute, Operand::Copy(src), _) = a.1 else { continue };
            let [prefix @ .., ProjectionElem::Field(..), ProjectionElem::Field(..)] = &src.projection[..] else { continue };
            if a.0.local.index() >= original.local_decls.len() && a.0.projection.is_empty() {
                let owner = Place::from(src.local).project_deeper(prefix, tcx);
                if owner.ty(&body.local_decls, tcx).ty.is_box() { pointers.insert(a.0.local, owner); }
            }
        }
    }
    let mut tested = BTreeMap::<_, Vec<_>>::new();
    for block in body.basic_blocks.iter() {
        let end = block.terminator();
        let TerminatorKind::SwitchInt { discr: Operand::Copy(flag), ref targets } = end.kind else { continue };
        if !flag.projection.is_empty() || flag.local.index() < original.local_decls.len()
            || !body.local_decls[flag.local].ty.is_bool() { continue; }
        let Some(&loc) = owners.get(&end.source_info.scope.index()) else { continue };
        if original[loc.block].is_cleanup != block.is_cleanup { continue; }
        let places = tested.entry(loc).or_default();
        // Only operations on the initialized edge before it rejoins the
        // absent edge are guarded. Later drops of siblings share the tag.
        let mut seen = BTreeSet::new();
        let mut work = vec![targets.target_for_value(0)];
        while let Some(bb) = work.pop() {
            let term = body[bb].terminator();
            if seen.insert(bb) && term.source_info.scope == end.source_info.scope {
                work.extend(term.successors().filter(|b| body[*b].is_cleanup == block.is_cleanup));
            }
        }
        work.push(targets.target_for_value(1));
        while let Some(bb) = work.pop() {
            if !seen.insert(bb) { continue; }
            let data = &body[bb];
            let term = data.terminator();
            if term.source_info.scope != end.source_info.scope || data.is_cleanup != block.is_cleanup { continue; }
            let mut record = |mut p: Place<'tcx>| {
                // For a nested Box the owner may itself be reached through
                // a pointer temporary created by the same lowering pass.
                for _ in 0..pointers.len() {
                    let Some(owner) = pointers.get(&p.local) else { break; };
                    if p.projection.first() != Some(&ProjectionElem::Deref) { break; }
                    p = owner.project_deeper(p.projection, tcx);
                }
                if !places.contains(&p) { places.push(p); }
            };
            if let TerminatorKind::Drop { place, .. } = term.kind { record(place); }
            for stmt in &data.statements {
                if let StatementKind::Assign(a) = &stmt.kind {
                    match a.1 {
                        Rvalue::Ref(_, _, p) if p.ty(&body.local_decls, tcx).ty.is_box() => record(p),
                        Rvalue::Discriminant(p) => record(p),
                        _ => {}
                    }
                }
            }
            work.extend(term.successors().filter(|b| body[*b].is_cleanup == block.is_cleanup));
        }
    }
    tested
}

/// Enumerate rustc's per-index move paths, including expanded subslices.
/// A missing index path inherits its parent's initialization.
fn scope_array<'tcx>(tcx: TyCtxt<'tcx>, rt: &mut Flow<'_, '_, 'tcx>, sites: &[Location],
                     after: bool, root: MovePathIndex, name: &str,
                     moved_at: &BTreeMap<BasicBlock, BTreeSet<MovePathIndex>>) -> Option<ScopeArray> {
    let mut parts = ScopeArray::default();
    let mut work = vec![(Some(root), name.to_owned())];
    while let Some((path, label)) = work.pop() {
        let Some(path) = path else { parts.left.push(label); continue };
        let ty = rt.md.move_paths[path].place.ty(&rt.body.local_decls, tcx).ty;
        let state = rt.state(sites, after, path);
        if !state.may_init {
            parts.moved.push(label);
        } else if state.may_uninit {
            // An initialization covering this slot can replace a moved value.
            // Only use the historical "no branch moved it" wording if none can.
            let parents = ancestors(rt.md, path);
            parts.may_be_refilled |= rt.md.inits.iter().any(|init| {
                let rustc_mir_dataflow::move_paths::InitLocation::Statement(at) = init.location else { return false };
                parents.contains(&init.path) && may_after(moved_at, &|s, l| moved_transfer(rt.md, rt.body, s, l), at, false).contains(&path)
            });
            parts.conditional.push(label);
        } else if state.sub_maybe.is_empty() && state.sub_moved.is_empty() {
            parts.left.push(label);
        } else if let TyKind::Array(_, len) = ty.kind() {
            let len = len.try_to_target_usize(tcx)?;
            let mut indexed = BTreeMap::new();
            let mut child = rt.md.move_paths[path].first_child;
            while let Some(ch) = child {
                let p = &rt.md.move_paths[ch];
                let Some(ProjectionElem::ConstantIndex { offset, from_end: false, .. }) = p.place.projection.last()
                    else { return None };
                indexed.insert(*offset, ch);
                child = p.next_sibling;
            }
            // Gaps have no move path and inherit the initialized parent.
            // Keep short arrays explicit and represent large gaps in constant space.
            let mut gap_end = len;
            let gap = |work: &mut Vec<_>, start: u64, end: u64| {
                if len > 64 && end.saturating_sub(start) > 1 {
                    work.push((None, format!("{label}[{start}..{end}]")));
                } else {
                    work.extend((start..end).rev().map(|i| (None, format!("{label}[{i}]"))));
                }
            };
            for (index, ch) in indexed.into_iter().rev() {
                gap(&mut work, index + 1, gap_end);
                work.push((Some(ch), format!("{label}[{index}]")));
                gap_end = index;
            }
            gap(&mut work, 0, gap_end);
        } else if payloads_gone(tcx, rt, sites, after, path,
                                    rustc_middle::ty::TypingEnv::post_analysis(tcx, rt.body.source.def_id())) {
            if let TyKind::Adt(adt, args) = ty.kind() {
                let children = descendants(rt.md, path);
                let transferred = |at| {
                    let moved = may_after(moved_at, &|s, l| moved_transfer(rt.md, rt.body, s, l), at, after);
                    children.iter().skip(1).any(|ch| moved.contains(ch))
                };
                let previously_moved = |child| rt.md.inits.iter().any(|init| {
                    let rustc_mir_dataflow::move_paths::InitLocation::Statement(at) = init.location else { return false };
                    ancestors(rt.md, child).contains(&init.path) &&
                        may_after(moved_at, &|s, l| moved_transfer(rt.md, rt.body, s, l), at, false).contains(&child)
                });
                if sites.iter().all(|at| children.iter().skip(1).any(|ch| !previously_moved(*ch) && rt.md.moves.iter().any(|mv|
                    mv.path == *ch && (mv.source != *at || after) && mv.source.dominates(*at, rt.body.basic_blocks.dominators()))))
                    && sites.iter().copied().all(transferred) {
                    parts.moved_payload.push(label.clone());
                } else if !sites.iter().copied().any(transferred) && adt.is_enum() {
                    // No payload moved on this edge. If just one variant can
                    // be empty without a move, the discriminant identifies it.
                    let env = rustc_middle::ty::TypingEnv::post_analysis(tcx, rt.body.source.def_id());
                    let variants: Vec<_> = adt.variants().iter().filter(|v|
                        v.fields.iter().all(|f| !f.ty(tcx, args).needs_drop(tcx, env))).collect();
                    if let [v] = &variants[..] { parts.absent_variant.push((label.clone(), v.name.to_string())); }
                }
            }
            parts.empty_payload.push(label);
        } else {
            // A move inside an element is not a move of the entire element.
            return None;
        }
    }
    if parts.moved.is_empty() && parts.conditional.is_empty() && parts.empty_payload.is_empty() { return None; }
    Some(parts)
}

/// An enum discriminant can survive while every droppable payload has
/// gone. An inactive downcast's maybe-uninit bit alone says nothing about
/// a destructor: inspect each variant's fields that actually need drop.
fn payloads_gone<'tcx>(tcx: TyCtxt<'tcx>, rt: &mut Flow<'_, '_, 'tcx>, sites: &[Location],
                            after: bool, path: MovePathIndex, env: rustc_middle::ty::TypingEnv<'tcx>) -> bool {
    let place = rt.md.move_paths[path].place;
    let ty = place.ty(&rt.body.local_decls, tcx).ty;
    let mut field_empty = |base, field, ty: rustc_middle::ty::Ty<'tcx>| {
        if !ty.needs_drop(tcx, env) { return true; }
        let p = tcx.mk_place_field(base, field, ty);
        let LookupResult::Exact(ch) = rt.md.rev_lookup.find(p.as_ref()) else { return false };
        !rt.state(sites, after, ch).may_init || payloads_gone(tcx, rt, sites, after, ch, env)
    };
    match *ty.kind() {
        TyKind::Adt(def, args) if !def.has_dtor(tcx) && !def.is_union() && !def.is_box() =>
            def.variants().iter_enumerated().all(|(v, variant)| {
                let base = if def.is_enum() { tcx.mk_place_downcast(place, def, v) } else { place };
                variant.fields.iter_enumerated().all(|(f, field)| field_empty(base, f, field.ty(tcx, args)))
            }),
        TyKind::Tuple(fields) => fields.iter().enumerate().all(|(i, ty)| field_empty(place, rustc_abi::FieldIdx::from_usize(i), ty)),
        _ => false,
    }
}

fn preceding_call<'tcx>(body: &Body<'tcx>, loc: Location, predicate: impl Fn(&Operand<'tcx>) -> bool) -> Option<Location> {
    let dom = body.basic_blocks.dominators();
    let mut block = loc.block;
    while let Some(pred) = dom.immediate_dominator(block) {
        if let TerminatorKind::Call { func, target: Some(target), .. } = &body.basic_blocks[pred].terminator().kind {
            if dom.dominates(*target, loc.block) && predicate(func) {
                return Some(body.terminator_loc(pred));
            }
        }
        block = pred;
    }
    None
}

fn is_residual_conversion<'tcx>(tcx: TyCtxt<'tcx>, func: &Operand<'tcx>) -> bool {
    func.const_fn_def().is_some_and(|(def, _)| {
        tcx.is_lang_item(def, rustc_hir::LangItem::TryTraitFromResidual)
            || tcx.is_lang_item(def, rustc_hir::LangItem::ResidualIntoTryType)
    })
}

#[cfg(test)]
#[test]
fn skipped_macro_residual_keeps_its_expansion_identity() {
    struct Check;
    impl rustc_driver::Callbacks for Check {
        fn config(&mut self, config: &mut rustc_interface::Config) {
            config.override_queries = Some(crate::portable::override_queries);
        }

        fn after_analysis<'tcx>(&mut self, _: &rustc_interface::interface::Compiler, tcx: TyCtxt<'tcx>) -> rustc_driver::Compilation {
            let id = tcx.hir_body_owners().find(|id| tcx.def_path_str(*id) == "expanded_residuals").unwrap();
            let bwf = crate::portable::get_body_with_borrowck_facts(tcx, id);
            let bindings = crate::expr_visitor_utils::BindingNameCache::new();
            let facts = body_facts(tcx, bwf, "expanded_residuals".into(), &bindings);
            let mut sites = bwf.body.basic_blocks.iter().filter_map(|data| {
                let term = data.terminator();
                let TerminatorKind::Call { func, .. } = &term.kind else { return None };
                is_residual_conversion(tcx, func).then_some(term.source_info.span.with_parent(None))
            }).collect::<Vec<_>>();
            sites.sort_by_key(|site| site.lo());
            let [skipped, live] = sites.as_slice() else { panic!("expected two residual conversions: {sites:?}") };
            // Pre-elaboration MIR contains both calls; only the second is
            // reachable after the unconditional break in the first block.
            assert_eq!(skipped.source_callsite(), live.source_callsite());
            assert_eq!(facts.skipped_residuals, BTreeSet::from([*skipped]));
            assert!(facts.residual_drops.iter().any(|drop| drop.site == *live && drop.path.as_deref() == Some("owner")));
            assert!(facts.residual_drops.iter().all(|drop| drop.site != *skipped));
            rustc_driver::Compilation::Stop
        }
    }

    let sysroot = std::process::Command::new("rustc").args(["--print", "sysroot"]).output().unwrap();
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/checked_only_macro_residual_1929.rs");
    let args = ["rustc", path, "--sysroot", std::str::from_utf8(&sysroot.stdout).unwrap().trim(),
        "--edition=2024", "--crate-type=lib", "-Awarnings", "-Zmir-opt-level=0", "-Zmaximal-hir-to-mir-coverage"].map(str::to_owned);
    rustc_driver::run_compiler(&args, &mut Check);
}

/// A MIR Drop of the whole value can dispatch to a variant with no drop
/// glue. Use the instantiated place type to describe what it can drop.
fn staged_drop_kind<'tcx>(tcx: TyCtxt<'tcx>, ty: Ty<'tcx>, env: TypingEnv<'tcx>) -> StagedDrop {
    use super::value_flow::always_needs_drop;
    if always_needs_drop(tcx, ty, env) { return StagedDrop::Resource; }
    let TyKind::Adt(def, args) = *ty.kind() else { return StagedDrop::Value };
    if !def.is_enum() { return StagedDrop::Value; }
    let mut fields = def.variants().iter().flat_map(|variant|
        variant.fields.iter().map(move |field| (variant.name, field.ty(tcx, args))))
        .filter(|(_, ty)| ty.needs_drop(tcx, env));
    let Some((variant, payload_ty)) = fields.next() else { return StagedDrop::Value };
    if fields.next().is_some() || !always_needs_drop(tcx, payload_ty, env) { return StagedDrop::Value; }
    let TyKind::Adt(payload, args) = *payload_ty.kind() else { return StagedDrop::Value };
    // Keep the full type in the column's drop note for generic payloads.
    if !args.is_empty() { return StagedDrop::Value; }
    StagedDrop::VariantPayload { variant: variant.to_string(), payload: tcx.item_name(payload.did()).to_string() }
}

fn called_closure<'tcx>(tcx: TyCtxt<'tcx>, func: &Operand<'tcx>) -> Option<&'tcx Body<'tcx>> {
    let (method, args) = func.const_fn_def()?;
    let trait_id = tcx.trait_of_assoc(method)?;
    if ![tcx.lang_items().fn_trait(), tcx.lang_items().fn_mut_trait(), tcx.lang_items().fn_once_trait()].contains(&Some(trait_id)) {
        return None;
    }
    let TyKind::Closure(id, _) = args.type_at(0).kind() else { return None };
    let local = id.as_local()?;
    Some(&crate::portable::get_body_with_borrowck_facts(tcx, local).body)
}

/// agg4 (NEVER-FN): how a call that never returns leaves, read from the
/// called body's own MIR: the caller's MIR is the same for each (`_7 =
/// spin() -> bb9`, no return edge, an unwind edge to its cleanup).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Divergence {
    /// Every path of the body goes round a loop with no way out, `loop {}`.
    LoopsForever,
    /// Every path ends the process, `std::process::exit` / `abort`: no
    /// destructor runs and nothing unwinds.
    Exits,
    /// Every path starts a panic, `panic!`, which unwinds the caller.
    Panics,
}

/// The `Divergence` of the function or local closure `func` calls: the
/// standard library's panic and process-ending functions by identity; a
/// function or closure of this crate by its MIR, where every path ends one
/// way (one that can return, or can end more than one way, `if n > 3 {
/// panic!() } else { loop {} }`, has none). A call that may unwind, inside
/// a loop, doesn't count as a way out (D41: unwinding is a note, off by
/// default).
pub(crate) fn callee_divergence<'tcx>(tcx: TyCtxt<'tcx>, func: &Operand<'tcx>) -> Option<Divergence> {
    divergence_of(tcx, func, 0)
}

fn divergence_of<'tcx>(tcx: TyCtxt<'tcx>, func: &Operand<'tcx>, depth: usize) -> Option<Divergence> {
    if super::draw_model::starts_panic(tcx, func) { return Some(Divergence::Panics); }
    let (def_id, _) = func.const_fn_def()?;
    if matches!(tcx.def_path_str(def_id).as_str(), "std::process::exit" | "std::process::abort") { return Some(Divergence::Exits); }
    if depth > 4 { return None; }
    let body: &Body<'tcx> = match called_closure(tcx, func) {
        Some(body) => body,
        None => {
            let local = def_id.as_local()?;
            if !matches!(tcx.def_kind(def_id), rustc_hir::def::DefKind::Fn | rustc_hir::def::DefKind::AssocFn) { return None; }
            &crate::portable::get_body_with_borrowck_facts(tcx, local).body
        }
    };
    let mut kinds = BTreeSet::new();
    let mut seen = BTreeSet::new();
    let mut work = vec![rustc_middle::mir::START_BLOCK];
    while let Some(bb) = work.pop() {
        if !seen.insert(bb) { continue; }
        let data = &body.basic_blocks[bb];
        match &data.terminator().kind {
            TerminatorKind::Return => return None,
            TerminatorKind::Call { func, target: None, .. } => { kinds.insert(divergence_of(tcx, func, depth + 1)?); }
            // (txfix27 C082: the crate's own code on the way that can
            // unwind, `{ let _bomb = Bomb; }` whose `Drop` panics before
            // `loop {}`, or a call of one of its functions, leaves the body
            // by unwinding instead: the caller's values are then dropped by
            // its cleanup. What the call does isn't one thing: say nothing.
            // (A `loop`'s `falseUnwind` or a `falseEdge` is the borrow
            // checker's edge, and std's own code, `eprintln!`, isn't
            // modelled as panicking.))
            TerminatorKind::Drop { place, unwind: rustc_middle::mir::UnwindAction::Continue | rustc_middle::mir::UnwindAction::Cleanup(_), .. }
                if place.ty(&body.local_decls, tcx).ty.walk().filter_map(|a| a.as_type()).any(|t|
                    t.ty_adt_def().and_then(|adt| tcx.adt_destructor(adt.did())).is_some_and(|d| d.did.is_local())) => return None,
            TerminatorKind::Call { func, unwind: rustc_middle::mir::UnwindAction::Continue | rustc_middle::mir::UnwindAction::Cleanup(_), .. }
                if func.const_fn_def().is_some_and(|(def, _)| def.is_local()) => return None,
            _ => {
                let next = real_successor_blocks(body, bb);
                // (A block with no way on that isn't one of these: `unreachable`,
                // inline assembly that never returns: say nothing.)
                if next.is_empty() { return None; }
                work.extend(next);
            }
        }
    }
    // (A path that goes round: a block of the body that reaches itself.)
    let cycles = seen.iter().any(|&start| {
        let mut reached = BTreeSet::new();
        let mut work = real_successor_blocks(body, start);
        while let Some(bb) = work.pop() {
            if bb == start { return true; }
            if !reached.insert(bb) || matches!(body.basic_blocks[bb].terminator().kind, TerminatorKind::Call { target: None, .. }) { continue; }
            work.extend(real_successor_blocks(body, bb));
        }
        false
    });
    if cycles { kinds.insert(Divergence::LoopsForever); }
    match kinds.len() { 1 => kinds.pop_first(), _ => None }
}

/// agg4 (NEVER-FN): the user's places in scope at the call at `at` (its
/// cleanup's drops, as MIR lists them on the call's unwind edge, though a
/// call that can't unwind, `spin()`'s `loop {}`, never runs them) that
/// hold something to drop there: each with whether it surely holds its
/// whole value (no move of it or its parts reaches the call).
pub(crate) fn scope_at_call<'tcx>(tcx: TyCtxt<'tcx>, body: &Body<'tcx>, at: Location) -> Vec<(Place<'tcx>, bool)> {
    let TerminatorKind::Call { unwind: UnwindAction::Cleanup(start), .. } = &body[at.block].terminator().kind else { return Vec::new() };
    let env = body.typing_env(tcx);
    let drops: Vec<Place<'tcx>> = cleanup_drops(body, *start).into_iter().map(|(_, place)| place)
        .filter(|place| place.projection.is_empty() && body.local_kind(place.local) == rustc_middle::mir::LocalKind::Temp
            && body.var_debug_info.iter().any(|v| matches!(v.value, rustc_middle::mir::VarDebugInfoContents::Place(p) if p.as_local() == Some(place.local)))
            || body.local_kind(place.local) == rustc_middle::mir::LocalKind::Arg && place.projection.is_empty())
        .filter(|place| place.ty(body, tcx).ty.needs_drop(tcx, env)).collect();
    if drops.is_empty() { return Vec::new(); }
    let md = MoveData::gather_moves(body, tcx, |_| true);
    let mut init = MaybeInitializedPlaces::new(tcx, body, &md).iterate_to_fixpoint(tcx, body, None).into_results_cursor(body);
    let mut uninit = MaybeUninitializedPlaces::new(tcx, body, &md).iterate_to_fixpoint(tcx, body, None).into_results_cursor(body);
    init.seek_before_primary_effect(at);
    uninit.seek_before_primary_effect(at);
    drops.into_iter().filter_map(|place| {
        let LookupResult::Exact(path) = md.rev_lookup.find(place.as_ref()) else { return None };
        // (Any part of it, maybe initialized: something is left to drop.)
        let mut parts = vec![path];
        let mut any = false;
        let mut whole = true;
        while let Some(p) = parts.pop() {
            any |= init.get().contains(p);
            whole &= !uninit.get().contains(p);
            let mut child = md.move_paths[p].first_child;
            while let Some(c) = child { parts.push(c); child = md.move_paths[c].next_sibling; }
        }
        any.then_some((place, whole))
    }).collect()
}

pub(crate) fn closure_has_no_return<'tcx>(tcx: TyCtxt<'tcx>, func: &Operand<'tcx>) -> bool {
    called_closure(tcx, func).is_some_and(|body| !closure_can_return(tcx, body))
}

fn closure_can_return<'tcx>(tcx: TyCtxt<'tcx>, closure: &Body<'tcx>) -> bool {
    let rows = Rows { tcx, body: closure };
    let mut work = vec![rustc_middle::mir::START_BLOCK];
    let mut seen = BTreeSet::new();
    while let Some(bb) = work.pop() {
        if !seen.insert(bb) { continue; }
        let data = &closure.basic_blocks[bb];
        if matches!(data.terminator().kind, TerminatorKind::Return) { return true; }
        let end = Location { block: bb, statement_index: data.statements.len() };
        work.extend(rows.real_succs(end).into_iter().map(|next| next.block));
    }
    false
}

/// Work out which normal blocks become unreachable when local closures
/// with no MIR return stop execution on each path. Retain the initiating
/// call when all paths into a skipped block go through the same cut.
fn skipped_closure_returns<'tcx>(tcx: TyCtxt<'tcx>, body: &Body<'tcx>) -> BTreeMap<BasicBlock, Option<Location>> {
    let mut reachable = BTreeSet::new();
    let mut cuts = Vec::new();
    let mut work = vec![rustc_middle::mir::START_BLOCK];
    while let Some(bb) = work.pop() {
        if !reachable.insert(bb) { continue; }
        if let TerminatorKind::Call { func, target: Some(target), .. } = &body.basic_blocks[bb].terminator().kind {
            if closure_has_no_return(tcx, func) {
                cuts.push((*target, Some(body.terminator_loc(bb))));
                continue;
            }
        }
        work.extend(real_successor_blocks(body, bb));
    }

    let mut skipped: BTreeMap<BasicBlock, Option<Location>> = BTreeMap::new();
    while let Some((bb, from)) = cuts.pop() {
        if reachable.contains(&bb) || is_unreachable(body, bb) { continue; }
        let from = match skipped.get(&bb) {
            Some(&prev) if prev == from || prev.is_none() => continue,
            Some(_) => None,
            None => from,
        };
        skipped.insert(bb, from);
        cuts.extend(real_successor_blocks(body, bb).into_iter().map(|target| (target, from)));
    }
    skipped
}

/// A reference argument can be a reborrow of the immediately preceding
/// call's result. Require the actual MIR return edge and the same place.
/// A join or another source of the operand leaves the origin unnamed.
pub(crate) fn reference_argument_source<'tcx>(tcx: TyCtxt<'tcx>, body: &Body<'tcx>, call: Span, index: usize) -> Option<(String, Option<&'static str>, bool)> {
    let mut reborrow = None;
    let mut calls = body.basic_blocks.iter_enumerated().filter_map(|(bb, data)| {
        let term = data.terminator();
        let TerminatorKind::Call { args, .. } = &term.kind else { return None };
        term.source_info.span.source_equal(call).then_some((bb, args))
    });
    let (bb, args) = calls.next()?;
    if calls.next().is_some() { return None; }
    let mut local = args.get(index)?.node.place()?.as_local()?;
    if !body.local_decls[local].ty.is_ref() { return None; }
    let [pred] = body.basic_blocks.predecessors()[bb].as_slice() else { return None };
    let TerminatorKind::Call { func, destination, target: Some(target), .. } =
        &body.basic_blocks[*pred].terminator().kind else { return None };

    // Trace only copies and reborrows that reach this operand on the
    // return edge. An indirect write could change a reference via an alias.
    for statement in body.basic_blocks[bb].statements.iter().rev() {
        match &statement.kind {
            StatementKind::Assign(assign) => {
                let (dst, rhs) = &**assign;
                if dst.is_indirect() { return None; }
                if dst.local != local { continue; }
                dst.as_local()?;
                local = match rhs {
                    Rvalue::Use(Operand::Copy(p) | Operand::Move(p)) => p.as_local()?,
                    Rvalue::Ref(_, kind, p) if p.projection.as_slice() == [ProjectionElem::Deref] => {
                        reborrow.get_or_insert(match kind {
                            BorrowKind::Shared => "shared", BorrowKind::Mut { .. } => "mutable", _ => return None,
                        });
                        p.local
                    }
                    _ => return None,
                };
            }
            StatementKind::StorageLive(l) | StatementKind::StorageDead(l) if *l != local => {}
            StatementKind::PlaceMention(_) | StatementKind::FakeRead(_) |
            StatementKind::AscribeUserType(..) | StatementKind::Nop => {}
            _ => return None,
        }
    }
    if *target != bb || destination.as_local()? != local || !body.local_decls[local].ty.is_ref() {
        return None;
    }
    let (callee, _) = func.const_fn_def()?;
    let either_input = callee.as_local().filter(|id| tcx.hir_maybe_body_owned_by(*id).is_some()).is_some_and(|id| {
        let inner = &crate::portable::get_body_with_borrowck_facts(tcx, id).body;
        inner.arg_count == 2 && inner.args_iter().all(|l| inner.local_decls[l].ty.is_ref())
            && super::call_relationships::return_arguments(tcx, inner, None)
                .is_some_and(|origins| origins == inner.args_iter().map(Some).collect())
    });
    Some((tcx.item_name(callee).to_string(), reborrow, either_input))
}

/// An ordinary call may return or unwind. For a call that cannot return,
/// distinguish a propagating panic from process termination or a closed loop.
fn scope_call_can_unwind<'tcx>(tcx: TyCtxt<'tcx>, body: &Body<'tcx>, loc: Location,
                              visiting: &mut Vec<rustc_hir::def_id::DefId>) -> bool {
    let TerminatorKind::Call { func, target, .. } = &body[loc.block].terminator().kind else { return false };
    let ty = func.ty(&body.local_decls, tcx);
    let callee = match *ty.kind() { TyKind::FnDef(id, _) => Some(id), _ => None };
    if !rustc_middle::ty::layout::fn_can_unwind(tcx, callee, ty.fn_sig(tcx).abi()) { return false; }
    let Some(id) = callee else { return true };
    if ["process_exit", "process_abort"].iter().any(|s| tcx.is_diagnostic_item(rustc_span::Symbol::intern(s), id)) { return false; }
    let closure = called_closure(tcx, func);
    // An opaque returning call can unwind. When looking for an unwind
    // route through a diverging body, follow local helpers as well: a
    // call to an empty helper before process::exit cannot start cleanup.
    if target.is_some() && closure.is_none_or(|b| closure_can_return(tcx, b))
        && (visiting.is_empty() || closure.is_none() && !id.is_local()) { return true; }
    use rustc_hir::LangItem::{Panic, PanicFmt, PanicDisplay, BeginPanic};
    if [Panic, PanicFmt, PanicDisplay, BeginPanic].iter().any(|i| tcx.is_lang_item(id, *i)) { return true; }
    let Some(inner) = closure.or_else(|| {
        let local = id.as_local()?;
        tcx.hir_maybe_body_owned_by(local)?;
        Some(&crate::portable::get_body_with_borrowck_facts(tcx, local).body)
    }) else { return false };
    let id = inner.source.def_id();
    if visiting.contains(&id) { return false; }
    visiting.push(id);
    let mut work = vec![rustc_middle::mir::START_BLOCK];
    let mut seen = BTreeSet::new();
    let mut propagates = false;
    while let Some(bb) = work.pop() {
        if !seen.insert(bb) { continue; }
        let term = inner[bb].terminator();
        let escapes = match term.unwind() {
            Some(UnwindAction::Continue) => true,
            Some(UnwindAction::Cleanup(start)) => cleanup_path(inner, *start).last()
                .is_some_and(|end| matches!(inner[end].terminator().kind, TerminatorKind::UnwindResume)),
            _ => false,
        };
        if escapes && match term.kind {
            TerminatorKind::Call { .. } => scope_call_can_unwind(tcx, inner, inner.terminator_loc(bb), visiting),
            TerminatorKind::Assert { .. } => true,
            TerminatorKind::Drop { place, .. } => {
                let env = rustc_middle::ty::TypingEnv::post_analysis(tcx, inner.source.def_id());
                if !place.ty(inner, tcx).ty.needs_drop(tcx, env) { false } else {
                    let md = MoveData::gather_moves(inner, tcx, |_| true);
                    let mut init = MaybeInitializedPlaces::new(tcx, inner, &md)
                        .iterate_to_fixpoint(tcx, inner, None).into_results_cursor(inner);
                    init.seek_before_primary_effect(inner.terminator_loc(bb));
                    match md.rev_lookup.find(place.as_ref()) {
                        LookupResult::Exact(p) | LookupResult::Parent(Some(p)) => init.get().contains(p),
                        LookupResult::Parent(None) => true,
                    }
                }
            }
            _ => false,
        } { propagates = true; break; }
        work.extend(real_successor_blocks(inner, bb));
    }
    visiting.pop();
    propagates
}

/// If dropping the old referent unwinds, rustc still installs the
/// replacement before continuing cleanup. Its staging local is empty
/// from that assignment onward.
fn cleanup_replacement<'tcx>(body: &Body<'tcx>, stmt: &rustc_middle::mir::Statement<'tcx>) -> Option<Local> {
    let StatementKind::Assign(a) = &stmt.kind else { return None };
    let Rvalue::Use(Operand::Move(source)) = a.1 else { return None };
    (a.0.projection.as_slice() == [ProjectionElem::Deref]
        && body.local_decls[a.0.local].ty.ref_mutability() == Some(rustc_hir::Mutability::Mut))
        .then(|| source.as_local()).flatten()
}

/// Borrowck MIR records pending drops on the cleanup edge. Read its
/// straight-line chain in execution order, following each drop's return.
fn cleanup_path<'a, 'tcx>(body: &'a Body<'tcx>, start: BasicBlock) -> impl Iterator<Item = BasicBlock> + use<'a, 'tcx> {
    let mut seen = BTreeSet::new();
    let mut next = Some(start);
    std::iter::from_fn(move || {
        let bb = next.take()?;
        let data = &body.basic_blocks[bb];
        if !seen.insert(bb) || !data.is_cleanup || !data.statements.iter().all(|s|
            matches!(s.kind, StatementKind::StorageDead(_) | StatementKind::Nop) || cleanup_replacement(body, s).is_some()) {
            return None;
        }
        next = match data.terminator().kind {
            TerminatorKind::Drop { target, .. } | TerminatorKind::Goto { target } => Some(target),
            _ => None,
        };
        Some(bb)
    })
}

fn cleanup_drops<'tcx>(body: &Body<'tcx>, start: BasicBlock) -> Vec<(Location, Place<'tcx>)> {
    let mut empty = BTreeSet::new();
    cleanup_path(body, start).filter_map(|bb| {
        let data = &body.basic_blocks[bb];
        empty.extend(data.statements.iter().filter_map(|s| match s.kind {
            StatementKind::StorageDead(local) => Some(local),
            _ => cleanup_replacement(body, s),
        }));
        match data.terminator().kind {
            TerminatorKind::Drop { place, .. } if !empty.contains(&place.local) => Some((body.terminator_loc(bb), place)),
            _ => None,
        }
    }).collect()
}

/// Trace the moves supplying a break result through MIR stores and
/// aggregates. A call's destination is a new value: its moved inputs
/// do not establish what it returns.
fn break_result_moves<'tcx>(
    body: &Body<'tcx>, result: Location, operand_span: Span, region: &BTreeMap<Location, Vec<Location>>,
    mut may_alias: impl FnMut(Place<'tcx>, Location) -> bool,
) -> Vec<(Location, Place<'tcx>)> {
    let mut moves = Vec::new();
    let mut seen = std::collections::HashSet::new();
    let mut work = vec![(result, None)];
    while let Some((loc, need)) = work.pop() {
        if !region.contains_key(&loc) || !operand_span.contains(body.source_info(loc).span)
            || !seen.insert((loc, need)) { continue; }
        let data = &body[loc.block];
        let stmt = data.statements.get(loc.statement_index);
        if let Some(StatementKind::Assign(assign)) = stmt.map(|s| &s.kind) {
            if need.is_none_or(|place| place_under(place, assign.0) || place_under(assign.0, place)) {
                // Follow whole stores. A projected use of a whole
                // aggregate needs field-sensitive provenance.
                if need.is_some_and(|place| place != assign.0) { continue; }
                let operands: &[Operand<'tcx>] = match &assign.1 {
                    Rvalue::Use(operand) => std::slice::from_ref(operand),
                    Rvalue::Aggregate(_, operands) => operands.raw.as_slice(),
                    _ => &[],
                };
                for operand in operands {
                    let Operand::Move(place) = *operand else { continue; };
                    moves.push((loc, place));
                    work.extend(region[&loc].iter().map(|&prev| (prev, Some(place))));
                }
                continue;
            }
        }
        let Some(place) = need else { continue; };
        let overlaps = |other| place_under(place, other) || place_under(other, place);
        let invalidates = match stmt.map(|s| &s.kind) {
            Some(StatementKind::StorageLive(local) | StatementKind::StorageDead(local)) => *local == place.local,
            Some(StatementKind::Assign(assign)) => assign.0.is_indirect(),
            // A call or destructor can replace an intermediate value
            // through a reference to its slot.
            None => match data.terminator().kind {
                TerminatorKind::Call { destination, .. } => overlaps(destination) || may_alias(place, loc),
                TerminatorKind::Drop { place: dropped, .. } => overlaps(dropped) || may_alias(place, loc),
                TerminatorKind::InlineAsm { .. } => true,
                _ => false,
            },
            _ => false,
        };
        if invalidates {
            continue;
        }
        work.extend(region[&loc].iter().map(|&prev| (prev, Some(place))));
    }
    moves
}

/// On entry to this while-let, real MIR edges lead straight to a pattern
/// binding before any test can skip the body. Unknown for branched entries.
pub(crate) fn loop_enters_pattern<'tcx>(tcx: TyCtxt<'tcx>, body: &Body<'tcx>, facts: &BodyFacts, head: Span, pattern: Span) -> bool {
    let mut loc = match body.basic_blocks.iter_enumerated().find(|(_, data)| {
        let t = data.terminator();
        t.source_info.span == head && matches!(t.kind, TerminatorKind::FalseUnwind { .. })
    }) {
        Some((bb, _)) => body.terminator_loc(bb),
        None => return false,
    };
    let bindings: BTreeSet<_> = facts.binding_sources.iter().filter(|s| s.runs && pattern.contains(s.site))
        .map(|s| s.location).collect();
    let rows = Rows { tcx, body };
    let mut seen = BTreeSet::new();
    while seen.insert(loc) {
        if bindings.contains(&loc) { return true; }
        let succs = rows.real_succs(loc);
        let [next] = succs.as_slice() else { break };
        loc = *next;
    }
    false
}

/// A repeated test of the same unchanged Boolean argument cannot take
/// the opposite edge inside a branch that already tested it.
fn simplify_repeated_argument_tests(body: &mut Body<'_>) -> bool {
    use rustc_middle::mir::visit::{PlaceContext, Visitor};

    #[derive(Default)]
    struct Changed(BTreeSet<Local>);
    impl<'tcx> Visitor<'tcx> for Changed {
        fn visit_local(&mut self, local: Local, context: PlaceContext, _: Location) {
            if matches!(context, PlaceContext::MutatingUse(_)) || context.may_observe_address() {
                self.0.insert(local);
            }
        }
    }

    let tests: Vec<_> = body.basic_blocks.iter_enumerated().filter_map(|(bb, data)| {
        let TerminatorKind::SwitchInt { discr, targets } = &data.terminator().kind else { return None };
        let local = discr.place()?.as_local()?;
        let argument = if body.args_iter().any(|arg| arg == local) {
            local
        } else {
            // The temporary is assigned immediately before its test.
            let StatementKind::Assign(assign) = &data.statements.last()?.kind else { return None };
            let Rvalue::Use(Operand::Copy(source)) = assign.1 else { return None };
            if assign.0.as_local() != Some(local) { return None; }
            source.as_local()?
        };
        if !body.args_iter().any(|arg| arg == argument) || !body.local_decls[argument].ty.is_bool() {
            return None;
        }
        Some((bb, argument, targets.target_for_value(0), targets.target_for_value(1)))
    }).collect();
    if tests.len() < 2 { return false; }
    let mut changed = Changed::default();
    changed.visit_body(body);
    let preds = body.basic_blocks.predecessors();
    let doms = body.basic_blocks.dominators();
    let mut replacements = Vec::new();
    for &(bb, argument, no, yes) in &tests {
        if changed.0.contains(&argument) || !doms.is_reachable(bb) { continue; }
        let edge_enters = |from: BasicBlock, target: BasicBlock| {
            preds[target].as_slice() == [from] && doms.dominates(target, bb)
        };
        for &(prior, arg, if_no, if_yes) in &tests {
            if arg != argument || prior == bb || if_no == if_yes || !doms.is_reachable(prior) { continue; }
            if edge_enters(prior, if_no) {
                replacements.push((bb, no));
                break;
            }
            if edge_enters(prior, if_yes) {
                replacements.push((bb, yes));
                break;
            }
        }
    }
    let changed = !replacements.is_empty();
    for (bb, target) in replacements {
        body.basic_blocks_mut()[bb].terminator_mut().kind = TerminatorKind::Goto { target };
    }
    changed
}

/// A comparison on the only edge into a repeated test determines that
/// test when neither input changes between the two evaluations.
fn simplify_adjacent_comparisons(body: &mut Body<'_>) -> bool {
    use rustc_middle::mir::{BasicBlockData, BinOp};
    use rustc_middle::mir::visit::{PlaceContext, Visitor};

    #[derive(Default)]
    struct Inputs {
        addressed: BTreeSet<Local>,
        writes: BTreeSet<(BasicBlock, Local)>,
    }
    impl<'tcx> Visitor<'tcx> for Inputs {
        fn visit_local(&mut self, local: Local, context: PlaceContext, loc: Location) {
            if context.may_observe_address() { self.addressed.insert(local); }
            if matches!(context, PlaceContext::MutatingUse(_)) {
                self.writes.insert((loc.block, local));
            }
        }
    }

    let comparison = |data: &BasicBlockData<'_>| {
        let TerminatorKind::SwitchInt { discr, targets } = &data.terminator().kind else { return None; };
        let StatementKind::Assign(assign) = &data.statements.last()?.kind else { return None; };
        if discr.place()?.as_local()? != assign.0.as_local()? { return None; }
        let Rvalue::BinaryOp(op @ (BinOp::Eq | BinOp::Ne | BinOp::Lt | BinOp::Le | BinOp::Gt | BinOp::Ge), operands) = &assign.1 else {
            return None;
        };
        let source = |operand: &Operand<'_>| {
            let local = operand.place()?.as_local()?;
            for st in data.statements[..data.statements.len() - 1].iter().rev() {
                match &st.kind {
                    StatementKind::Assign(assign) if assign.0.as_local() == Some(local) => {
                        let Rvalue::Use(Operand::Copy(place)) = &assign.1 else { return None; };
                        return place.as_local();
                    }
                    StatementKind::Assign(assign) if assign.0.as_local().is_some() => {}
                    StatementKind::StorageLive(other) | StatementKind::StorageDead(other) if *other != local => {}
                    _ => return None,
                }
            }
            None
        };
        Some(((*op, [source(&operands.0)?, source(&operands.1)?]), targets.target_for_value(0), targets.target_for_value(1)))
    };
    let mut inputs = None;
    let mut replacements = Vec::new();
    let preds = body.basic_blocks.predecessors();
    for (bb, data) in body.basic_blocks.iter_enumerated() {
        let &[prior] = preds[bb].as_slice() else { continue; };
        if bb == prior { continue; }
        let Some((key, no, yes)) = comparison(data) else { continue; };
        let Some((prior_key, prior_no, prior_yes)) = comparison(&body[prior]) else { continue; };
        if key != prior_key || prior_no == prior_yes { continue; }
        let inputs = inputs.get_or_insert_with(|| {
            let mut inputs = Inputs::default();
            inputs.visit_body(body);
            inputs
        });
        if key.1.iter().any(|&local| inputs.addressed.contains(&local) || inputs.writes.contains(&(bb, local)) || inputs.writes.contains(&(prior, local))) {
            continue;
        }
        replacements.push((bb, if bb == prior_no { no } else { yes }));
    }
    for &(bb, target) in &replacements {
        body.basic_blocks_mut()[bb].terminator_mut().kind = TerminatorKind::Goto { target };
    }
    !replacements.is_empty()
}

impl<'a, 'tcx> Cx<'a, 'tcx> {
    fn name(&self, p: Place<'tcx>) -> Option<String> {
        self.names.name(self.tcx, self.body, p)
    }

    fn is_user(&self, p: Place<'tcx>) -> bool {
        self.names.root(p).is_some()
    }

    fn row_of(&self, l: Location) -> usize {
        self.rows.row.get(&l).copied().unwrap_or(0)
    }

    /// Named places moved into a call argument. At a join, follow each real
    /// predecessor to the assignment that supplies the argument on that path.
    fn moved_argument_sources(
        &self, call: Location, operand: Place<'tcx>, runs: &BTreeSet<rustc_middle::mir::BasicBlock>,
    ) -> Vec<(Location, Place<'tcx>)> {
        let mut inputs = Vec::new();
        let mut work = vec![(call, operand)];
        let mut seen = std::collections::HashSet::new();
        while let Some((at, place)) = work.pop() {
            if !seen.insert((at, place)) { continue; }
            if self.is_user(place) {
                inputs.push((at, place));
                continue;
            }
            let Some(local) = place.as_local() else { continue };
            let data = &self.body[at.block];
            let definition = data.statements[..at.statement_index].iter().enumerate().rev().find(|(_, st)| {
                match &st.kind {
                    StatementKind::Assign(a) => a.0.local == local,
                    StatementKind::StorageLive(l) | StatementKind::StorageDead(l) => *l == local,
                    _ => false,
                }
            });
            if let Some((i, st)) = definition {
                if let StatementKind::Assign(a) = &st.kind {
                    if let (true, Rvalue::Use(Operand::Move(source))) = (a.0 == place, &a.1) {
                        work.push((Location { block: at.block, statement_index: i }, *source));
                    }
                }
                continue;
            }
            for pred in super::rows::real_predecessors(self.body, at.block) {
                let data = &self.body[pred];
                if !runs.contains(&pred) || data.is_cleanup
                    || matches!(data.terminator().kind, TerminatorKind::Call { destination, .. } if destination.local == local)
                {
                    continue;
                }
                work.push((self.body.terminator_loc(pred), place));
            }
        }
        inputs
    }

    /// Follow the reaching definitions of the temporaries staging an aggregate
    /// operand. An implicit reborrow has its own issue location. A raw address,
    /// a scalar read through a reference, and a call result are not that loan.
    fn operand_loans(
        &self, operand: &Operand<'tcx>, at: Location, issued: &BTreeMap<Location, usize>,
        runs: &BTreeSet<rustc_middle::mir::BasicBlock>, carried: &impl Fn(Place<'tcx>, Location) -> Vec<usize>, out: &mut Vec<AggregateLoan>,
    ) {
        let Some(place) = operand.place() else { return };
        let construction = at.block;
        let doms = self.body.basic_blocks.dominators();
        // A reference can already exist before the branch that selects it.
        // Its use as an operand, as well as its issue, can be conditional.
        let mut record = |loan, issued, site: Location| {
            let conditional = !doms.dominates(site.block, construction);
            if let Some(existing) = out.iter_mut().find(|b| b.loan == loan && b.issued == issued) {
                existing.conditional &= conditional;
            } else {
                out.push(AggregateLoan { loan, issued, conditional });
            }
        };
        let mut work = vec![(place, at)];
        let mut seen = std::collections::HashSet::new();
        while let Some((place, at)) = work.pop() {
            let ty = decl_place_ty(self.tcx, self.body, place);
            if !seen.insert((place, at)) || ty.is_raw_ptr() || regions_of(ty).is_empty() {
                continue;
            }
            if self.is_user(place) {
                for id in carried(place, at) {
                    record(id, false, at);
                }
                continue;
            }
            if !place.projection.is_empty() { continue; }
            let block = &self.body.basic_blocks[at.block];
            let def = block.statements[..at.statement_index].iter().enumerate().rev().find(|(_, st)| match &st.kind {
                StatementKind::Assign(a) => a.0.local == place.local,
                StatementKind::StorageLive(l) | StatementKind::StorageDead(l) => *l == place.local,
                _ => false,
            });
            if let Some((i, st)) = def {
                let StatementKind::Assign(a) = &st.kind else { continue };
                if a.0 != place { continue; }
                let loc = Location { block: at.block, statement_index: i };
                match &a.1 {
                    // rustc can reborrow the reference it just staged for an
                    // explicit borrow. Follow only a dereference of that temp.
                    Rvalue::Ref(_, _, p) if !self.is_user(*p) && p.projection.as_slice() == [ProjectionElem::Deref]
                        && self.body.local_decls[p.local].ty.is_ref() => work.push((Place::from(p.local), loc)),
                    Rvalue::Ref(..) => {
                        if let Some(&id) = issued.get(&loc) {
                            record(id, true, loc);
                        }
                    }
                    Rvalue::Aggregate(_, ops) => work.extend(ops.iter().rev().filter_map(|o| o.place().map(|p| (p, loc)))),
                    Rvalue::Use(o) | Rvalue::Repeat(o, _) | Rvalue::Cast(_, o, _) => work.extend(o.place().map(|p| (p, loc))),
                    _ => {}
                }
            } else {
                for &pred in self.body.basic_blocks.predecessors()[at.block].iter().rev() {
                    let data = &self.body.basic_blocks[pred];
                    let loc = Location { block: pred, statement_index: data.statements.len() };
                    if !runs.contains(&pred) || data.is_cleanup || !self.r.real_succs(loc).iter().any(|s| s.block == at.block) { continue; }
                    if matches!(data.terminator().kind, TerminatorKind::Call { destination, .. } if destination.local == place.local) {
                        // The result may keep argument loans. They restrict
                        // access, but do not identify what the result points to.
                        for id in carried(place, Location { block: at.block, statement_index: 0 }) {
                            record(id, false, loc);
                        }
                    } else {
                        work.push((place, loc));
                    }
                }
            }
        }
    }

    /// The macro (as written, `println!`) whose expansion a span is in,
    /// if it isn't a desugaring.
    fn macro_of(&self, sp: Span) -> Option<String> {
        if !sp.from_expansion() || sp.desugaring_kind().is_some() {
            return None;
        }
        self.macro_name(sp)
    }

    /// The macro a location's code is in: its span is in the expansion,
    /// or it is a user-written argument (`s` in `println!("{}", s)`, or
    /// `list` in `"{list:?}"`) the expansion uses.
    fn macro_at(&self, l: Location) -> Option<String> {
        let sp = self.body.source_info(l).span;
        if let Some(m) = self.macro_of(sp) {
            return Some(m);
        }
        let hir_id = rustc_utils::BodyExt::location_to_hir_id(self.body, l);
        let nodes = std::iter::once(self.tcx.hir_node(hir_id)).chain(self.tcx.hir_parent_iter(hir_id).map(|(_, n)| n));
        for n in nodes.take(12) {
            let sp = match n {
                rustc_hir::Node::Expr(e) => e.span,
                rustc_hir::Node::Stmt(st) => st.span,
                rustc_hir::Node::Block(b) => b.span,
                rustc_hir::Node::LetStmt(ls) => ls.span,
                _ => return None,
            };
            if sp.from_expansion() && sp.desugaring_kind().is_none() {
                return self.macro_name(sp);
            }
        }
        None
    }

    fn macro_name(&self, sp: Span) -> Option<String> {
        let cs = sp.source_callsite();
        let t = self.tcx.sess.source_map().span_to_snippet(cs).ok()?;
        let i = t.find('!')?;
        Some(format!("{}!", t[..i].trim()))
    }

    /// The callee as the user wrote it: `String::from`, `push_str`,
    /// `println!`.
    fn call_name(&self, fn_span: Span, func: &Operand<'tcx>, at: Location) -> String {
        if let Some(m) = self.macro_of(fn_span) {
            return m;
        }
        // The call as the HIR has it: a method's name, a path's text, or the
        // callee expression (`factory()` in `factory()(s)`).
        let sm = self.tcx.sess.source_map();
        let hid = rustc_utils::BodyExt::location_to_hir_id(self.body, at);
        if let rustc_hir::Node::Expr(e) = self.tcx.hir_node(hid) {
            if !e.span.from_expansion() {
                match &e.kind {
                    rustc_hir::ExprKind::MethodCall(seg, ..) => return seg.ident.to_string(),
                    rustc_hir::ExprKind::Call(callee, _) => {
                        if let Ok(t) = sm.span_to_snippet(callee.span) {
                            let t = t.trim();
                            return super::draw_model::without_generic_args(t);
                        }
                    }
                    _ => {}
                }
            }
        }
        let t = self.tcx.sess.source_map().span_to_snippet(fn_span).unwrap_or_default();
        let head = t.split('(').next().unwrap_or("").trim();
        let head = head.rsplit('.').next().unwrap_or(head).trim();
        let head = super::draw_model::without_generic_args(head);
        let head = head.as_str();
        // An operator (`v[..]`, `a + b`) or desugaring calls a trait
        // method the source doesn't name: the method's own name.
        let written = t.contains('(') && !head.is_empty() && head.chars().all(|c| c.is_alphanumeric() || c == '_' || c == ':');
        if written {
            return head.to_string();
        }
        match func.const_fn_def() {
            Some((did, _)) => self.tcx.item_name(did).to_string(),
            None if head.is_empty() => "<call>".into(),
            None => head.to_string(),
        }
    }

    /// The user-visible destination of a value stored into `place` at
    /// `loc`: a user place, or (through MIR temporaries on nearby rows)
    /// the variable, struct field, call or closure that consumes it.
    fn dest_name(&self, place: Place<'tcx>, loc: Location, depth: usize) -> String {
        match self.destination(place, loc, depth) {
            (name, true, _) if name == "<temp>" => "<temporary Vec>".into(),
            (name, _, _) => name,
        }
    }

    /// The flag means the value is inside a vector element. Its fields
    /// aren't fields of the column that owns the vector.
    fn destination(&self, place: Place<'tcx>, loc: Location, depth: usize) -> (String, bool, Option<Place<'tcx>>) {
        let (name, element, dest, _, _, _) = self.destination_part(place, loc, depth, None, false);
        (name, element, dest)
    }

    /// `destination` of one field `part` of a temporary aggregate (the
    /// operand it was built from): a use that moves another field of the
    /// temporary (`c = move (_t.1)` for a loan in `_t.0`) is not where this
    /// part goes. The flag says the use took exactly this field, so the
    /// name is the part's own (`c`, not `c.0`).
    /// When a temporary borrow feeds an implicit autoderef (`Deref::deref` / `DerefMut::deref_mut`)
    /// generated for a method call (`self.a.iter_mut()`, `s.trim()`, `grid.iter()`),
    /// advance to that consuming MIR `Call` location using MIR dataflow and the enclosing
    /// `ExprKind::MethodCall` `HirId`.
    fn resolve_autoderef_call(&self, at: Location, func: &Operand<'tcx>, dest: Place<'tcx>) -> Location {
        if super::draw_model::occurrence_protocol(self.tcx, self.body, at) != Some("deref")
            || super::draw_model::call_protocol(self.tcx, func) != Some("deref")
        {
            return at;
        }
        let hid = rustc_utils::BodyExt::location_to_hir_id(self.body, at);
        // An explicit `*x` is a written dereference, not an implicit autoderef.
        if matches!(self.tcx.hir_node(hid), rustc_hir::Node::Expr(e) if matches!(e.kind, rustc_hir::ExprKind::Unary(rustc_hir::UnOp::Deref, _))) {
            return at;
        }
        let method_hid = match self.tcx.hir_node(hid) {
            rustc_hir::Node::Expr(e) if !e.span.from_expansion() && matches!(e.kind, rustc_hir::ExprKind::MethodCall(..)) => Some(hid),
            _ => match self.tcx.parent_hir_node(hid) {
                rustc_hir::Node::Expr(e)
                    if !e.span.from_expansion()
                        && matches!(e.kind, rustc_hir::ExprKind::MethodCall(_, receiver, ..) if receiver.hir_id == hid) =>
                {
                    Some(e.hir_id)
                }
                _ => None,
            },
        };
        let Some(method_hid) = method_hid else { return at; };
        let mut cur_local = dest.local;
        let mut cur_at = at;
        for _ in 0..8 {
            let prev_local = cur_local;
            let mut next: Option<(Location, bool, Local)> = None;
            for (bb, data) in self.body.basic_blocks.iter_enumerated() {
                if data.is_cleanup { continue; }
                for st in &data.statements {
                    if let StatementKind::Assign(a) = &st.kind {
                        let uses_cur = match &a.1 {
                            Rvalue::Use(Operand::Move(p) | Operand::Copy(p))
                            | Rvalue::Ref(_, _, p)
                            | Rvalue::Cast(_, Operand::Move(p) | Operand::Copy(p), _) => p.local == cur_local,
                            _ => false,
                        };
                        if uses_cur && a.0.projection.is_empty() && !self.body.local_decls[a.0.local].is_user_variable() {
                            cur_local = a.0.local;
                        }
                    }
                }
                if let TerminatorKind::Call { args, func: next_func, destination: next_dest, .. } = &data.terminator().kind {
                    let next_at = Location { block: bb, statement_index: data.statements.len() };
                    if next_at != cur_at
                        && args.iter().any(|a| matches!(&a.node, Operand::Move(p) | Operand::Copy(p) if p.local == cur_local))
                    {
                        let is_deref = super::draw_model::call_protocol(self.tcx, next_func) == Some("deref");
                        let next_hid = rustc_utils::BodyExt::location_to_hir_id(self.body, next_at);
                        if !is_deref && next_hid == method_hid {
                            return next_at;
                        }
                        if is_deref {
                            next = Some((next_at, true, next_dest.local));
                            break;
                        }
                    }
                }
            }
            if let Some((next_at, true, next_local)) = next {
                cur_at = next_at;
                cur_local = next_local;
            } else if cur_local == prev_local {
                break;
            }
        }
        at
    }

    fn destination_part(&self, place: Place<'tcx>, loc: Location, depth: usize, part: Option<rustc_abi::FieldIdx>, holder: bool) -> (String, bool, Option<Place<'tcx>>, bool, FactDest, bool) {
        if let Some(n) = self.name(place) {
            return (n, false, Some(place), false, FactDest::Place(PlaceId::new(self.tcx, place)), false);
        }
        if place.local == RETURN_PLACE {
            return ("<return>".into(), false, None, false, FactDest::Return, false);
        }
        if depth > 6 || !place.projection.is_empty() {
            return ("<temp>".into(), false, None, false, FactDest::Temporary(PlaceId::new(self.tcx, place)), false);
        }
        // A MIR temporary is assigned once and used once: follow it to
        // that use (whatever the rows in between).
        let tmp = place.local;
        // (A `match`'s scrutinee built from parts, `match (&mut x, y) { .. }`,
        // holds each part while the match runs: what each arm binds out of
        // it differs per arm, so no one binding holds a part as it is built.
        // A scrutinee that is itself the reference, `match &o`, is followed
        // to the binding that reborrows through it, below.)
        // (The single renderer's facts only: the default output is 2.x's.)
        let single = holder;
        let scrutinee = (single && part.is_some()).then(|| self.body.basic_blocks.iter().flat_map(|data| &data.statements)
            .find(|st| matches!(&st.kind, StatementKind::PlaceMention(p) if p.as_local() == Some(tmp)))
            .and_then(|st| self.scrutinee_holder(st.source_info.span))).flatten();
        let mut best: Option<(String, bool, Option<Place<'tcx>>, FactDest, bool)> = None;
        let mut took_part = false;
        for &bb in self.body.basic_blocks.reverse_postorder() {
            let data = &self.body.basic_blocks[bb];
            if data.is_cleanup || best.is_some() {
                continue;
            }
            for (i, st) in data.statements.iter().enumerate() {
                let here = Location { block: bb, statement_index: i };
                let StatementKind::Assign(asg) = &st.kind else { continue };
                let (lhs, rv) = &**asg;
                if lhs.local == tmp {
                    continue;
                }
                let is_tmp = |o: &Operand<'tcx>| matches!(o, Operand::Move(p) | Operand::Copy(p) if p.local == tmp && p.projection.is_empty());
                // (`c = move (_t.0)`: a field of the temporary, not what it
                // points to: `*_t` reads through a reference, it doesn't
                // pass the reference on.)
                let in_tmp = |o: &Operand<'tcx>| {
                    matches!(o, Operand::Move(p) | Operand::Copy(p)
                        if p.local == tmp && p.projection.iter().all(|e| matches!(e, ProjectionElem::Field(..))))
                };
                // (Which field of the temporary the use reads, when it reads
                // one: for a `part`, a read of another field doesn't move it.)
                let field_read = |o: &Operand<'tcx>| match o {
                    Operand::Move(p) | Operand::Copy(p) if p.local == tmp => match p.projection.first() {
                        Some(ProjectionElem::Field(f, _)) => Some((*f, p.projection.len() == 1)),
                        _ => None,
                    },
                    _ => None,
                };
                // (A part of a temporary aggregate goes only where that field
                // goes, a move's too: `let (x, _) = (s, q)` moves q into the
                // tuple's unbound field 1, not into x.)
                // (lfJ: a binding in code that never runs, an or-pattern's
                // alternative after an irrefutable one, `(x, _) | (_, x)`,
                // takes nothing: the part stays in the temporary, which
                // drops it.)
                if let (Some(part), Rvalue::Use(o)) = (part, rv) {
                    if let Some((f, exact)) = field_read(o) {
                        if f != part || !self.runs.contains(&bb) { continue; }
                        if exact && best.is_none() {
                            let (d, element, dest, _, fact_dest, raw_ptr) = self.destination_part(*lhs, here, depth + 1, None, false);
                            best = Some((d, element, dest, fact_dest, raw_ptr));
                            took_part = true;
                            continue;
                        }
                    }
                }
                // An operand of arithmetic or a comparison: copied to
                // compute it, not into the result's place.
                let operand = match rv {
                    Rvalue::BinaryOp(_, ab) => is_tmp(&ab.0) || is_tmp(&ab.1),
                    Rvalue::UnaryOp(_, o) => is_tmp(o),
                    _ => false,
                };
                if operand {
                    best = Some(("<operand>".into(), false, None, FactDest::Operand(here), false));
                    continue;
                }
                let field = match rv {
                    Rvalue::Use(o) => in_tmp(o).then_some(None),
                    Rvalue::Cast(_, o, _) => is_tmp(o).then_some(None),
                    Rvalue::Aggregate(k, ops) => ops.iter_enumerated().find(|(_, o)| is_tmp(o))
                        .map(|(f, _)| Some((&**k, f))),
                    Rvalue::Ref(_, _, p) => (p.local == tmp && p.projection.first() == Some(&ProjectionElem::Deref)
                        && !(self.body.local_decls[tmp].is_ref_for_guard()
                            && p.projection[1..].contains(&ProjectionElem::Deref))).then_some(None),
                    Rvalue::RawPtr(_, p) => (p.local == tmp && p.projection.as_slice() == [ProjectionElem::Deref]).then_some(None),
                    _ => None,
                };
                let Some(field) = field else { continue };
                // (bk1 W4: a reborrow through the temporary that runs on one
                // path only, an arm's binding of `match &opt { Some(s) => … }`,
                // isn't who holds the loan as it is taken: the binding exists
                // only in its arm. The match (or `if let`) holds it, through
                // its scrutinee, until an arm binds.)
                // (A `let … else` binds on its own row, on the one path that
                // goes on: followed as before; so is a binding on the
                // scrutinee's own row, `if let Some(x) = &o && …` on one line,
                // where x exists on that row on the path that matches.)
                let construct = || self.body.basic_blocks.iter().flat_map(|data| &data.statements)
                    .find(|st| matches!(&st.kind, StatementKind::PlaceMention(p) if p.as_local() == Some(tmp)))
                    .and_then(|st| self.scrutinee_holder(st.source_info.span));
                if single && matches!(rv, Rvalue::Ref(..)) && !self.reaches_without_branch(loc, here) && self.row_of(here) != self.row_of(loc) {
                    if let Some((construct_name, kind)) = construct() {
                        if best.is_none() { best = Some((construct_name.into(), false, None, FactDest::Scrutinee(kind), false)); }
                        continue;
                    }
                }
                if best.is_some() {
                    continue;
                }
                // The array is initialized inside the allocation. The Vec
                // returned by this very expansion owns its elements. If
                // evaluating another element can leave before constructing
                // the array (e.g. `?`), only the move into a temp is certain.
                if matches!(rv, Rvalue::Aggregate(k, _) if matches!(**k, AggregateKind::Array(_))) {
                    if let Some(&(call, result)) = self.vec_results.get(&st.source_info.span.ctxt().outer_expn()) {
                        return if self.row_of(loc) == self.row_of(call) && !self.replaces_after_call(call) && self.reaches_without_branch(loc, here) {
                            let (name, _, dest, _, fact_dest, _) = self.destination_part(result, call, depth + 1, None, false);
                            let fact_dest = if dest.is_none() && name == "<temp>" { FactDest::Operand(call) } else { fact_dest };
                            (name, true, dest, false, fact_dest, false)
                        } else {
                            ("<temp>".into(), false, None, false, FactDest::Temporary(PlaceId::new(self.tcx, place)), false)
                        };
                    }
                }
                let tuple_member = field.filter(|(k, _)| matches!(k, AggregateKind::Tuple | AggregateKind::Adt(..))).map(|(_, f)| f);
                let (d, element, dest, inner_took, inner_fact_dest, inner_raw) = self.destination_part(*lhs, here, depth + 1, tuple_member, holder);
                // Raw pointers aren't modelled as reference holders (#194/#1251:
                // `let p: *mut i32 = &mut x;` draws no borrow into `p`). Only trace
                // a raw-pointer coercion when it feeds a MIR `Call` terminator
                // (e.g. `std::ptr::eq(r, &input)` or `read_raw_slot(&mut slot, ..)`),
                // so the borrow is attributed to that call rather than swallowed by
                // an enclosing macro.
                if matches!(rv, Rvalue::RawPtr(..)) && !matches!(inner_fact_dest, FactDest::Call(_)) {
                    continue;
                }
                let raw_ptr = inner_raw || matches!(rv, Rvalue::RawPtr(..));
                if inner_took {
                    best = Some((d, element, dest, inner_fact_dest, raw_ptr));
                    continue;
                }
                let closure = matches!(rv, Rvalue::Aggregate(k, _) if matches!(**k, AggregateKind::Closure(..)));
                let member = field.filter(|(k, _)| !element && matches!(k, AggregateKind::Tuple | AggregateKind::Adt(..)));
                let dest = if let Some((kind, field)) = member {
                    dest.and_then(|p| direct_holders::operand_place(self.tcx, self.body, p, kind, field))
                } else {
                    dest
                };
                let fact_dest = if closure {
                    match inner_fact_dest {
                        FactDest::Call(at) => {
                            let is_self_call = super::draw_model::occurrence_protocol(self.tcx, self.body, at) == Some("closure-call")
                                && matches!(&self.body[at.block].terminator().kind,
                                    TerminatorKind::Call { args, .. }
                                    if args.first().and_then(|a| a.node.place()).is_some_and(|p| p.local == lhs.local));
                            if is_self_call { FactDest::Call(at) } else { FactDest::ClosureCall(at) }
                        }
                        FactDest::Place(p) => FactDest::ClosurePlace(p),
                        other => other,
                    }
                } else if member.is_some() {
                    match dest {
                        Some(p) => FactDest::Place(PlaceId::new(self.tcx, p)),
                        None if !holder && matches!(inner_fact_dest, FactDest::Place(_)) =>
                            FactDest::Temporary(PlaceId::new(self.tcx, place)),
                        None => inner_fact_dest,
                    }
                } else {
                    inner_fact_dest
                };
                let name = match field {
                    _ if closure => format!("closure {d}"),
                    _ if member.is_some() && !d.starts_with('<') && !d.ends_with("()") => {
                        let (kind, field) = member.unwrap();
                        let name = match kind {
                            AggregateKind::Adt(id, variant, ..) =>
                                self.tcx.adt_def(*id).variant(*variant).fields[field].name.to_string(),
                            _ => field.index().to_string(),
                        };
                        // An enum variant's payload has no place expression
                        // (`w.0` on an Option is E0609): say it in words, as
                        // `place_wording` does for MIR places. A part of a
                        // place already in words is a "field of" it.
                        let prose = d.starts_with("the ") || d.starts_with("field ");
                        match kind {
                            AggregateKind::Adt(id, variant, ..) if self.tcx.adt_def(*id).is_enum() => {
                                let def = self.tcx.adt_def(*id).variant(*variant);
                                let payload = format!("the {} payload of {d}", def.name);
                                if def.fields.len() == 1 { payload } else { format!("field {name} of {payload}") }
                            }
                            _ if prose => format!("field {name} of {d}"),
                            _ => format!("{d}.{name}"),
                        }
                    }
                    _ => d,
                };
                best = Some((name, element, dest, fact_dest, raw_ptr));
            }
            if let TerminatorKind::Call { args, fn_span, func, destination, .. } = &data.terminator().kind {
                if best.is_none() {
                    if let Some(matched_arg) = args.iter().find(|a| matches!(&a.node, Operand::Move(p) | Operand::Copy(p) if p.local == tmp)) {
                        let at = Location { block: bb, statement_index: data.statements.len() };
                        let expansion = data.terminator().source_info.span.ctxt().outer_expn();
                        let arg_is_raw = matched_arg.node.ty(self.body, self.tcx).is_raw_ptr();
                        best = Some(if self.vec_results.get(&expansion).is_some_and(|(call, _)| *call == at)
                            && args.first().is_some_and(|a| a.node.place().is_some_and(|p| p.as_local() == Some(tmp))) {
                            // from_elem takes the staged first argument even when
                            // it returns an empty vector; count evaluation can exit.
                            let repeat = func.const_fn_def().is_some_and(|(d, _)| self.tcx.is_diagnostic_item(rustc_span::Symbol::intern("vec_from_elem"), d));
                            let count = args.get(1).and_then(|a| a.node.constant()).and_then(|c|
                                c.const_.try_eval_target_usize(self.tcx, self.body.typing_env(self.tcx)));
                            if repeat && (count.is_none_or(|n| n == 0) || self.row_of(loc) != self.row_of(at) || self.replaces_after_call(at) || !self.reaches_without_branch(loc, at)) {
                                ("<temp>".into(), false, None, FactDest::Temporary(PlaceId::new(self.tcx, place)), false)
                            } else {
                                let (name, _, dest, _, fact_dest, _) = self.destination_part(*destination, at, depth + 1, None, false);
                                let fact_dest = if dest.is_none() && name == "<temp>" { FactDest::Operand(at) } else { fact_dest };
                                (name, true, dest, fact_dest, false)
                            }
                        } else if depth > 0
                            && fn_span.desugaring_kind().is_none()
                            && args.first().is_some_and(|a| a.node.place().is_some_and(|p| p.local == tmp))
                            && matches!(matched_arg.node.ty(self.body, self.tcx).kind(), TyKind::Array(..))
                            && func.const_fn_def().is_some_and(|(d, _)| self.tcx.is_lang_item(d, rustc_hir::LangItem::IntoIterIntoIter))
                        {
                            // A temporary array holding this reference (e.g. `[&a.0[0].0].into_iter()`)
                            // is consumed by value as `self`; `into_iter` does not borrow the referent.
                            ("<temp>".into(), false, None, FactDest::Temporary(PlaceId::new(self.tcx, place)), false)
                        } else {
                            let call_at = self.resolve_autoderef_call(at, func, *destination);
                            (format!("{}()", self.call_name(*fn_span, func, at)), false, None, FactDest::Call(call_at), arg_is_raw)
                        });
                    }
                }
            }
        }
        // (A part of a `match`'s scrutinee no one binding takes as it is:
        // the match holds it, whatever one arm binds.)
        if let Some((construct_name, kind)) = scrutinee.filter(|_| !took_part) {
            return (construct_name.into(), false, None, false, FactDest::Scrutinee(kind), false);
        }
        let (name, element, dest, fact_dest, raw_ptr) = best.unwrap_or_else(|| ("<temp>".into(), false, None, FactDest::Temporary(PlaceId::new(self.tcx, place)), false));
        (name, element, dest, took_part, fact_dest, raw_ptr)
    }

    /// The written construct whose scrutinee an expression is, as a holder
    /// token the renderer words (`holder_text`): a `match`, an `if let`, a
    /// `while let`. None for any other (a `let` statement's pattern, a
    /// desugaring).
    fn scrutinee_holder(&self, span: rustc_span::Span) -> Option<(&'static str, ScrutineeKind)> {
        if span.from_expansion() || span.desugaring_kind().is_some() { return None; }
        let tcx = self.tcx;
        let mut found = None;
        struct Find<'a, 'tcx> { tcx: TyCtxt<'tcx>, span: rustc_span::Span, found: &'a mut Option<(&'static str, ScrutineeKind)> }
        impl<'tcx> rustc_hir::intravisit::Visitor<'tcx> for Find<'_, 'tcx> {
            type NestedFilter = rustc_middle::hir::nested_filter::OnlyBodies;
            fn maybe_tcx(&mut self) -> TyCtxt<'tcx> { self.tcx }
            fn visit_expr(&mut self, e: &'tcx rustc_hir::Expr<'tcx>) {
                use rustc_hir::{ExprKind, MatchSource};
                match e.kind {
                    ExprKind::Match(scrutinee, _, MatchSource::Normal) if scrutinee.span == self.span => *self.found = Some(("<match>", ScrutineeKind::Match)),
                    ExprKind::Let(l) if l.init.span == self.span => {
                        let looped = self.tcx.hir_parent_iter(e.hir_id).take(4).any(|(_, n)| matches!(n,
                            rustc_hir::Node::Expr(rustc_hir::Expr { kind: ExprKind::Loop(_, _, rustc_hir::LoopSource::While, _), .. })));
                        *self.found = Some(if looped { ("<while let>", ScrutineeKind::WhileLet) } else { ("<if let>", ScrutineeKind::IfLet) });
                    }
                    _ => {}
                }
                rustc_hir::intravisit::walk_expr(self, e);
            }
        }
        let body = tcx.hir_body_owned_by(self.body.source.def_id().expect_local());
        rustc_hir::intravisit::Visitor::visit_body(&mut Find { tcx, span, found: &mut found }, body);
        found
    }

    fn replaces_after_call(&self, call: Location) -> bool {
        let TerminatorKind::Call { destination, target: Some(next), .. } = self.body.basic_blocks[call.block].terminator().kind else { return false };
        let TerminatorKind::Drop { place, target, .. } = self.body.basic_blocks[next].terminator().kind else { return false };
        self.body.basic_blocks[target].statements.iter().any(|s| matches!(&s.kind,
            StatementKind::Assign(a) if a.0 == place && matches!(&a.1, Rvalue::Use(Operand::Move(p)) if *p == destination)))
    }

    fn reaches_without_branch(&self, mut at: Location, target: Location) -> bool {
        let original = &self.body.basic_blocks[at.block];
        let source = original.statements.get(at.statement_index).and_then(|st| match &st.kind {
            StatementKind::Assign(asg) => match &asg.1 {
                Rvalue::Use(op) => op.place().filter(|p| self.is_user(*p)),
                _ => None,
            },
            _ => None,
        });
        let overwrites = |place| source.is_some_and(|p| places_conflict(self.tcx, self.body, p, place, PlaceConflictBias::Overlap));
        let mut start = at.statement_index + 1;
        let mut seen = BTreeSet::new();
        loop {
            let data = &self.body.basic_blocks[at.block];
            let stop = if at.block == target.block { target.statement_index } else { data.statements.len() };
            if data.statements.get(start..stop).is_some_and(|stmts| stmts.iter().any(|s|
                matches!(&s.kind, StatementKind::Assign(asg) if overwrites(asg.0)))) { return false; }
            if at.block == target.block {
                return at.statement_index <= stop;
            }
            if matches!(&data.terminator().kind, TerminatorKind::Call { destination, func, .. } if overwrites(*destination) || closure_has_no_return(self.tcx, func)) {
                return false;
            }
            start = 0;
            if !seen.insert(at.block) {
                return false;
            }
            at.statement_index = self.body.basic_blocks[at.block].statements.len();
            match self.r.real_succs(at).as_slice() {
                [next] => at = *next,
                _ => return false,
            }
        }
    }

    fn place_ev(&self, l: Location, place: Place<'tcx>, fact: Fact) -> (usize, Ev) {
        let mut event = self.ev(l, fact);
        event.1.place = Some(PlaceId::new(self.tcx, place));
        if matches!(event.1.fact, Fact::Move { .. } | Fact::Copy { .. }) {
            if let Some(StatementKind::Assign(a)) = self.body[l.block].statements.get(l.statement_index).map(|s| &s.kind) {
                if matches!(a.1, Rvalue::BinaryOp(..) | Rvalue::UnaryOp(..)) {
                    event.1.dest = Some(FactDest::Operand(l));
                } else {
                    let (_, _, dest_place, _, fact_dest, _) = self.destination_part(a.0, l, 0, None, false);
                    event.1.destination = dest_place.map(|p| PlaceId::new(self.tcx, p));
                    event.1.dest = Some(fact_dest);
                }
            } else if l.statement_index == self.body[l.block].statements.len()
                && matches!(self.body[l.block].terminator().kind, TerminatorKind::Call { .. })
            {
                event.1.dest = Some(FactDest::Call(l));
            }
        }
        event
    }

    fn ev(&self, l: Location, fact: Fact) -> (usize, Ev) {
        let row = self.rows.event_row.get(&l).copied().unwrap_or_else(|| self.row_of(l));
        // An early exit's drop sits where the exit is: its column and arm.
        let at = self.rows.early_exit.get(&l).map_or(l, |(_, x)| *x);
        let mut order = self.rows.order(l);
        if matches!(fact, Fact::BorrowEnd { .. }) {
            order.2 = 1;
        }
        let ev = Ev { destination: None, dest: None, loan_holders: BTreeSet::new(), location: l, display_location: at, drop_route: DropRoute::Normal, place: None, occurrence: Occurrence { at: l, exit: (at != l).then_some(at), successor: None }, end_places: vec![], holder_proofs: vec![], exact_end_places: vec![], wording_end_places: vec![], operand_end_places: vec![], stopped_references: BTreeSet::new(), lender_writable: false, continuing_places: vec![], continuing_iterator: None, collection_released: false, collection_shared_holder: None, fieldless_operand: None, caller_slot: None, transfer_paths: vec![], col: self.rows.col.get(&at).copied().unwrap_or(0), arm: self.rows.arm_of(at), fact, order };
        (row, ev)
    }
}

/// A None constructor stored directly, or staged immediately before the
/// old value's Drop terminator and installed on its normal return edge.
pub(super) fn assigned_none<'tcx>(tcx: TyCtxt<'tcx>, body: &Body<'tcx>, at: Location, lhs: Place<'tcx>, rv: &Rvalue<'tcx>) -> bool {
    let none = |rv: &Rvalue<'tcx>| matches!(rv, Rvalue::Aggregate(k, _) if matches!(**k, AggregateKind::Adt(def, variant, ..)
        if tcx.is_lang_item(tcx.adt_def(def).variant(variant).def_id, rustc_hir::LangItem::OptionNone)));
    if none(rv) { return true; }
    let Rvalue::Use(Operand::Move(tmp)) = rv else { return false };
    if at.statement_index != 0 || !tmp.as_local().is_some_and(|l| body.local_kind(l) == rustc_middle::mir::LocalKind::Temp) {
        return false;
    }
    let preds = &body.basic_blocks.predecessors()[at.block];
    !preds.is_empty() && preds.iter().all(|&bb| {
        matches!(body[bb].terminator().kind, TerminatorKind::Drop { place, target, .. } if place == lhs && target == at.block)
            && body[bb].statements.last().is_some_and(|stmt| matches!(&stmt.kind, StatementKind::Assign(a) if a.0 == *tmp && none(&a.1)))
    })
}

/// Where to read what `place` held before the assignment at `loc`: if
/// MIR drops the old value first (`drop(s) -> bb; bb: s = ..`), before
/// those drops; else at `loc`.
fn before_reassign_drop<'tcx>(body: &Body<'tcx>, loc: Location, place: Place<'tcx>) -> Vec<Location> {
    if loc.statement_index != 0 {
        return vec![loc];
    }
    let preds = &body.basic_blocks.predecessors()[loc.block];
    let drops: Vec<Location> = preds
        .iter()
        .filter(|p| matches!(&body.basic_blocks[**p].terminator().kind, TerminatorKind::Drop { place: dp, .. } if same_place(*dp, place)))
        .map(|p| Location { block: *p, statement_index: body.basic_blocks[*p].statements.len() })
        .collect();
    if drops.is_empty() { vec![loc] } else { drops }
}

/// A loan borrowck doesn't track (see `body_facts`), before it becomes a
/// `LoanInfo`.
struct Untracked<'tcx> {
    source: LoanSource,
    /// Where it is taken (none for a parameter's: it comes with the call).
    at: Option<Location>,
    /// The origins it starts in, at which points.
    issue: Vec<(Origin, Point)>,
    lender: String,
    kind: FactBorrowKind,
    /// The borrowed place (an untracked borrow).
    place: Option<Place<'tcx>>,
    /// Where the reference is put.
    assigned: Place<'tcx>,
    param: Option<Local>,
}

struct Flow<'a, 'mir, 'tcx> {
    /// Sampling an unwind edge includes operand moves and excludes the call result.
    unwind_from: Option<Location>,
    body: &'mir Body<'tcx>,
    md: &'a MoveData<'tcx>,
    init: ResultsCursor<'mir, 'tcx, MaybeInitializedPlaces<'a, 'tcx>>,
    uninit: ResultsCursor<'mir, 'tcx, MaybeUninitializedPlaces<'a, 'tcx>>,
    ever: ResultsCursor<'mir, 'tcx, EverInitializedPlaces<'a, 'tcx>>,
}

/// Raw init state of one move path over a set of locations.
struct InitState {
    may_init: bool,
    part_may_init: bool,
    may_uninit: bool,
    ever_init: bool,
    /// Descendant paths that are maybe-uninit / definitely uninit.
    sub_maybe: Vec<MovePathIndex>,
    sub_moved: Vec<MovePathIndex>,
    /// The path is a Box whose payload (`*b`) was moved out (`let x =
    /// *b;`): `b` is partly moved (its allocation is still owned and
    /// freed at its scope end; nothing in it can be used).
    payload_moved: bool,
    payload_maybe: bool,
}

impl InitState {
    fn word(&self) -> &'static str {
        match (self.may_init, self.may_uninit) {
            (true, false) if !self.sub_maybe.is_empty() || !self.sub_moved.is_empty() => "partly",
            (true, false) => "own",
            (true, true) => "maybe",
            (false, _) if self.ever_init => "moved",
            (false, _) => "unassigned",
        }
    }
}

/// The locals the MIR mentions at `loc` and before it in its block on
/// the same row, latest first.
fn used_on_row(body: &Body<'_>, rows: &RowModel, loc: Location) -> Vec<Local> {
    use rustc_middle::mir::visit::{PlaceContext, Visitor};
    struct Locals(Vec<Local>);
    impl<'tcx> Visitor<'tcx> for Locals {
        fn visit_local(&mut self, l: Local, _: PlaceContext, _: Location) {
            if !self.0.contains(&l) {
                self.0.push(l);
            }
        }
    }
    let row = rows.row.get(&loc).copied();
    let data = &body.basic_blocks[loc.block];
    let mut out = Vec::new();
    for i in (0..=loc.statement_index).rev() {
        let l = Location { block: loc.block, statement_index: i };
        if rows.row.get(&l).copied() != row {
            break;
        }
        let mut v = Locals(Vec::new());
        match data.statements.get(i) {
            // (A storage marker uses nothing: `StorageDead(r)` doesn't make
            // r the loan's last user.)
            Some(st) if matches!(st.kind, StatementKind::StorageDead(_) | StatementKind::StorageLive(_)) => {}
            Some(st) => v.visit_statement(st, l),
            None => v.visit_terminator(data.terminator(), l),
        }
        for x in v.0 {
            if !out.contains(&x) {
                out.push(x);
            }
        }
    }
    out
}

/// Which move paths a move-out may have emptied (and nothing re-assigned
/// since), at each block's entry: tells a `maybe` that may have been
/// moved from one that may never have been assigned.
fn maybe_moved_entry(body: &Body<'_>, md: &MoveData<'_>) -> BTreeMap<rustc_middle::mir::BasicBlock, BTreeSet<MovePathIndex>> {
    may_entry(body, BTreeSet::new(), &|set, loc| moved_transfer(md, body, set, loc))
}

/// Which move paths may never have been given a value (since their
/// variable's storage started), at each block's entry: a place that is
/// uninitialized on every path and in none of these was moved out on
/// every path.
fn maybe_unassigned_entry(body: &Body<'_>, md: &MoveData<'_>) -> BTreeMap<rustc_middle::mir::BasicBlock, BTreeSet<MovePathIndex>> {
    let start: BTreeSet<MovePathIndex> = md
        .move_paths
        .iter_enumerated()
        .filter(|(_, mp)| mp.place.local.index() > body.arg_count)
        .map(|(m, _)| m)
        .collect();
    may_entry(body, start, &|set, loc| unassigned_transfer(md, body, set, loc))
}

/// A forward "may" dataflow (union at joins) over the non-cleanup blocks,
/// as the set at each block's entry.
fn may_entry(
    body: &Body<'_>,
    start: BTreeSet<MovePathIndex>,
    transfer: &dyn Fn(&mut BTreeSet<MovePathIndex>, Location),
) -> BTreeMap<rustc_middle::mir::BasicBlock, BTreeSet<MovePathIndex>> {
    let mut entry: BTreeMap<rustc_middle::mir::BasicBlock, BTreeSet<MovePathIndex>> = BTreeMap::new();
    entry.insert(rustc_middle::mir::START_BLOCK, start);
    let rpo: Vec<_> = body.basic_blocks.reverse_postorder().to_vec();
    let mut changed = true;
    while changed {
        changed = false;
        for &bb in &rpo {
            let data = &body.basic_blocks[bb];
            if data.is_cleanup {
                continue;
            }
            let mut set = entry.get(&bb).cloned().unwrap_or_default();
            for i in 0..=data.statements.len() {
                transfer(&mut set, Location { block: bb, statement_index: i });
            }
            for succ in data.terminator().successors() {
                let e = entry.entry(succ).or_default();
                let before = e.len();
                e.extend(set.iter().copied());
                changed |= e.len() != before;
            }
        }
    }
    entry
}

/// txfix4 follow-up: which move paths were moved out on every path (and
/// not given a value since), at each block's entry: a forward "must"
/// dataflow (intersection at joins) of `moved_transfer` over the
/// non-cleanup blocks. Only moves count, never an inactive variant's
/// payload. A block no non-cleanup block reaches has no entry.
fn must_moved_entry(body: &Body<'_>, md: &MoveData<'_>) -> BTreeMap<rustc_middle::mir::BasicBlock, BTreeSet<MovePathIndex>> {
    let mut entry: BTreeMap<rustc_middle::mir::BasicBlock, BTreeSet<MovePathIndex>> = BTreeMap::new();
    entry.insert(rustc_middle::mir::START_BLOCK, BTreeSet::new());
    let rpo: Vec<_> = body.basic_blocks.reverse_postorder().to_vec();
    let mut changed = true;
    while changed {
        changed = false;
        for &bb in &rpo {
            let data = &body.basic_blocks[bb];
            if data.is_cleanup { continue; }
            let Some(mut set) = entry.get(&bb).cloned() else { continue };
            for i in 0..=data.statements.len() {
                moved_transfer(md, body, &mut set, Location { block: bb, statement_index: i });
            }
            for succ in data.terminator().successors() {
                match entry.get_mut(&succ) {
                    Some(e) => {
                        let before = e.len();
                        e.retain(|m| set.contains(m));
                        changed |= e.len() != before;
                    }
                    None => {
                        entry.insert(succ, set.clone());
                        changed = true;
                    }
                }
            }
        }
    }
    entry
}

/// The set of a [`may_entry`] dataflow after `loc`.
fn may_after(
    entry: &BTreeMap<rustc_middle::mir::BasicBlock, BTreeSet<MovePathIndex>>,
    transfer: &dyn Fn(&mut BTreeSet<MovePathIndex>, Location),
    loc: Location,
    after: bool,
) -> BTreeSet<MovePathIndex> {
    let mut set = entry.get(&loc.block).cloned().unwrap_or_default();
    for i in 0..loc.statement_index + usize::from(after) {
        transfer(&mut set, Location { block: loc.block, statement_index: i });
    }
    set
}

/// A variable's new storage has no assignment yet. When its storage
/// ends, that path no longer describes an in-scope unassigned variable.
fn unassigned_transfer(md: &MoveData<'_>, body: &Body<'_>, set: &mut BTreeSet<MovePathIndex>, loc: Location) {
    match body.basic_blocks[loc.block].statements.get(loc.statement_index).map(|s| &s.kind) {
        Some(StatementKind::StorageLive(l)) => {
            if let LookupResult::Exact(root) = md.rev_lookup.find(Place::from(*l).as_ref()) {
                set.extend(descendants(md, root));
            }
        }
        Some(StatementKind::StorageDead(l)) => set.retain(|m| md.move_paths[*m].place.local != *l),
        _ => {}
    }
    for ii in md.init_loc_map[loc].iter() {
        for d in descendants(md, md.inits[*ii].path) {
            set.remove(&d);
        }
    }
}

fn moved_transfer(md: &MoveData<'_>, body: &Body<'_>, set: &mut BTreeSet<MovePathIndex>, loc: Location) {
    // A variable's storage starting or ending forgets its moves: a `let`
    // in a loop body starts each iteration unassigned, not "moved" by the
    // previous iteration's scope end.
    if let Some(StatementKind::StorageLive(l) | StatementKind::StorageDead(l)) =
        body.basic_blocks[loc.block].statements.get(loc.statement_index).map(|s| &s.kind)
    {
        set.retain(|m| md.move_paths[*m].place.local != *l);
        // MoveData also marks StorageDead as a deinitialization. This
        // transfer tracks moves of values within the local's lifetime.
        return;
    }
    for mo in md.loc_map[loc].iter() {
        set.extend(descendants(md, md.moves[*mo].path));
    }
    for ii in md.init_loc_map[loc].iter() {
        for d in descendants(md, md.inits[*ii].path) {
            set.remove(&d);
        }
    }
}

/// What a `Drop` of a place does, from its init state where it runs:
/// a Box whose payload was moved out still frees its allocation.
fn drop_how(st: &InitState) -> DropHow {
    match (st.may_init, st.may_uninit) {
        (true, false) if st.payload_moved || st.payload_maybe || !st.sub_moved.is_empty() || !st.sub_maybe.is_empty() => DropHow::DropsRest,
        (true, false) => DropHow::Drops,
        (true, true) => DropHow::DropsIfInit,
        _ => DropHow::NothingToDrop,
    }
}

fn descendants(md: &MoveData<'_>, mpi: MovePathIndex) -> Vec<MovePathIndex> {
    let mut out = Vec::new();
    let mut work = vec![mpi];
    while let Some(m) = work.pop() {
        out.push(m);
        let mut c = md.move_paths[m].first_child;
        while let Some(ch) = c {
            work.push(ch);
            c = md.move_paths[ch].next_sibling;
        }
    }
    out
}

fn ancestors(md: &MoveData<'_>, mpi: MovePathIndex) -> Vec<MovePathIndex> {
    let mut out = vec![mpi];
    let mut p = md.move_paths[mpi].parent;
    while let Some(x) = p {
        out.push(x);
        p = md.move_paths[x].parent;
    }
    out
}

impl Flow<'_, '_, '_> {
    fn state(&mut self, locs: &[Location], after: bool, mpi: MovePathIndex) -> InitState {
        let anc = ancestors(self.md, mpi);
        let desc = descendants(self.md, mpi);
        let mut s = InitState {
            may_init: false,
            part_may_init: false,
            may_uninit: false,
            ever_init: false,
            sub_maybe: Vec::new(),
            sub_moved: Vec::new(),
            payload_moved: false,
            payload_maybe: false,
        };
        let mut sub_init: BTreeSet<MovePathIndex> = BTreeSet::new();
        let mut sub_uninit: BTreeSet<MovePathIndex> = BTreeSet::new();
        for &l in locs {
            if after {
                self.init.seek_after_primary_effect(l);
                self.uninit.seek_after_primary_effect(l);
                self.ever.seek_after_primary_effect(l);
            } else {
                self.init.seek_before_primary_effect(l);
                self.uninit.seek_before_primary_effect(l);
                self.ever.seek_before_primary_effect(l);
            }
            // A call's destination is initialized on its return edge, which
            // "after the call" in the cursor doesn't include.
            let returned: Option<MovePathIndex> = match &self.body.basic_blocks[l.block].terminator().kind {
                TerminatorKind::Call { destination, target: Some(_), .. } if after && self.unwind_from.is_none() && l.statement_index == self.body.basic_blocks[l.block].statements.len() => {
                    match self.md.rev_lookup.find(destination.as_ref()) {
                        LookupResult::Exact(d) => Some(d),
                        LookupResult::Parent(_) => None,
                    }
                }
                _ => None,
            };
            let set_by_call = |m: MovePathIndex| returned.is_some_and(|d| ancestors(self.md, m).contains(&d));
            if set_by_call(mpi) {
                s.may_init = true;
            } else {
                s.may_init |= self.init.get().contains(mpi);
                s.may_uninit |= self.uninit.get().contains(mpi);
            }
            for d in desc.iter().skip(1) {
                if set_by_call(*d) {
                    sub_init.insert(*d);
                    continue;
                }
                if self.uninit.get().contains(*d) {
                    sub_uninit.insert(*d);
                }
                if self.init.get().contains(*d) {
                    sub_init.insert(*d);
                }
            }
            for i in self.ever.get().iter() {
                let p = self.md.inits[i].path;
                if anc.contains(&p) || desc.contains(&p) {
                    s.ever_init = true;
                }
            }
        }
        s.part_may_init = !sub_init.is_empty();
        for d in sub_uninit {
            let payload = self.md.move_paths[d].parent == Some(mpi)
                && self.md.move_paths[d].place.projection.last() == Some(&ProjectionElem::Deref);
            if sub_init.contains(&d) {
                s.payload_maybe |= payload;
                s.sub_maybe.push(d)
            } else {
                s.payload_moved |= payload;
                s.sub_moved.push(d)
            }
        }
        s
    }
}

/// Appends an event `ev` onto `evs` for source `row`.
fn push(evs: &mut BTreeMap<usize, Vec<Ev>>, (row, ev): (usize, Ev)) {
    evs.entry(row).or_default().push(ev);
}

/// Computes all MIR ownership, borrow, loan, drop, control-flow leg, join, loop,
/// and per-row state facts for a single body by orchestrating Stages 1–8.
pub fn body_facts<'tcx>(
    tcx: TyCtxt<'tcx>,
    bwf: &BodyWithBorrowckFacts<'tcx>,
    func: String,
    bindings: &crate::expr_visitor_utils::BindingNameCache,
) -> BodyFacts {
    let body = &bwf.body;
    let def_id = body.source.def_id();
    let typing_env = rustc_middle::ty::TypingEnv::post_analysis(tcx, def_id);
    let r = Rows { tcx, body };
    let names = Names::new(tcx, body, bindings);
    let mut switches = super::control::switch_exits(tcx, body, &names.bindings);
    let rows = r.build(&switches);
    let constant_refs = constant_ref_locals(body);
    let vec_results = body.basic_blocks.iter_enumerated().filter_map(|(bb, data)| {
        let term = data.terminator();
        let TerminatorKind::Call { func, destination, .. } = &term.kind else { return None };
        let (did, _) = func.const_fn_def()?;
        let expansion = term.source_info.span.ctxt().outer_expn();
        (super::is_vec_expansion(tcx, expansion)
            && (tcx.is_diagnostic_item(rustc_span::Symbol::intern("box_assume_init_into_vec_unsafe"), did)
                || tcx.is_diagnostic_item(rustc_span::Symbol::intern("vec_from_elem"), did)))
            .then_some((expansion, (Location { block: bb, statement_index: data.statements.len() }, *destination)))
    }).collect();
    let borrow_spelling = super::borrow_spelling::BorrowSpelling::collect(tcx, def_id.expect_local());
    let cx_runs = crate::facts::draw_model::running_blocks(tcx, body);
    let cx = Cx { tcx, body, names, rows, r, vec_results, borrow_spelling, runs: cx_runs };
    let skipped_closure_returns = skipped_closure_returns(tcx, body);
    let mut notes: Vec<String> = Vec::new();

    // Stage 1: variables, runtime/drop/wording MIR bodies, dataflow cursors, flags, columns.
    let vars = setup::collect_variables(tcx, body, typing_env, &cx);
    let move_data = MoveData::gather_moves(body, tcx, |_| true);
    let moved_entry = maybe_moved_entry(body, &move_data);
    let unassigned_entry = maybe_unassigned_entry(body, &move_data);
    let rb = setup::build_runtime_bodies(tcx, body, typing_env);
    let drop_md = MoveData::gather_moves(&rb.drop_body, tcx, |_| true);
    let rt_md = MoveData::gather_moves(&rb.rt_body, tcx, |_| true);
    let rt_moved_entry = maybe_moved_entry(&rb.rt_body, &rt_md);
    let rt_must_moved_entry = must_moved_entry(&rb.rt_body, &rt_md);
    let rt_unassigned_entry = maybe_unassigned_entry(&rb.rt_body, &rt_md);
    let wording_moves = (rb.repeated_arguments || rb.repeated_comparisons)
        .then(|| maybe_moved_entry(&rb.wording_body_owned, &rt_md));
    let wording_body = if wording_moves.is_some() { &rb.wording_body_owned } else { &rb.rt_body };
    let mut cursors = setup::FlowCursors {
        flow: Flow {
            unwind_from: None,
            body,
            md: &move_data,
            init: MaybeInitializedPlaces::new(tcx, body, &move_data).iterate_to_fixpoint(tcx, body, None).into_results_cursor(body),
            uninit: MaybeUninitializedPlaces::new(tcx, body, &move_data).iterate_to_fixpoint(tcx, body, None).into_results_cursor(body),
            ever: EverInitializedPlaces::new(body, &move_data).iterate_to_fixpoint(tcx, body, None).into_results_cursor(body),
        },
        drop_init: MaybeInitializedPlaces::new(tcx, &rb.drop_body, &drop_md)
            .iterate_to_fixpoint(tcx, &rb.drop_body, None).into_results_cursor(&rb.drop_body),
        drop_uninit: MaybeUninitializedPlaces::new(tcx, &rb.drop_body, &drop_md)
            .iterate_to_fixpoint(tcx, &rb.drop_body, None).into_results_cursor(&rb.drop_body),
        wording_init: rb.repeated_comparisons.then(|| {
            MaybeInitializedPlaces::new(tcx, wording_body, &rt_md).iterate_to_fixpoint(tcx, wording_body, None)
                .into_results_cursor(wording_body)
        }),
        scope_wording: rb.repeated_arguments.then(|| Flow {
            unwind_from: None,
            body: wording_body,
            md: &rt_md,
            init: MaybeInitializedPlaces::new(tcx, wording_body, &rt_md).exclude_inactive_in_otherwise()
                .iterate_to_fixpoint(tcx, wording_body, None).into_results_cursor(wording_body),
            uninit: MaybeUninitializedPlaces::new(tcx, wording_body, &rt_md).mark_inactive_variants_as_uninit()
                .include_inactive_in_otherwise().iterate_to_fixpoint(tcx, wording_body, None).into_results_cursor(wording_body),
            ever: EverInitializedPlaces::new(wording_body, &rt_md).iterate_to_fixpoint(tcx, wording_body, None).into_results_cursor(wording_body),
        }),
        rt: Flow {
            unwind_from: None,
            body: &rb.rt_body,
            md: &rt_md,
            init: MaybeInitializedPlaces::new(tcx, &rb.rt_body, &rt_md).exclude_inactive_in_otherwise().iterate_to_fixpoint(tcx, &rb.rt_body, None).into_results_cursor(&rb.rt_body),
            uninit: MaybeUninitializedPlaces::new(tcx, &rb.rt_body, &rt_md).mark_inactive_variants_as_uninit().include_inactive_in_otherwise().iterate_to_fixpoint(tcx, &rb.rt_body, None).into_results_cursor(&rb.rt_body),
            ever: EverInitializedPlaces::new(&rb.rt_body, &rt_md).iterate_to_fixpoint(tcx, &rb.rt_body, None).into_results_cursor(&rb.rt_body),
        },
        storage: MaybeStorageLive::new(std::borrow::Cow::Owned(always_storage_live_locals(body)))
            .iterate_to_fixpoint(tcx, body, None)
            .into_results_cursor(body),
        inscope: Borrows::new(tcx, body, &bwf.region_inference_context, &bwf.borrow_set)
            .iterate_to_fixpoint(tcx, body, None).into_results_cursor(body),
    };
    let flags = setup::collect_call_and_lender_flags(tcx, bwf, body, &rb, &switches, &mut cursors.inscope);
    let cols = setup::collect_columns_and_short_circuits(tcx, body, def_id, typing_env, &cx, &move_data, &rb.runs, &mut switches);

    // Run Stages 2–8 inside a block so borrows of `cx`, `switches`, and `cols` end before assembling `BodyFacts`.
    let nll_rows;
    let (
        projected_columns,
        for_loops,
        call_relationships,
        loans,
        closure_captures,
        closure_capture_list,
        binding_loans,
        never_return_drops,
        returned_reference_loans,
        closure_result_loans,
        payload_holders,
        drop_holders,
        returned_operand_loans,
        variant_constructions,
        events_data,
        first_line,
        last_line,
        uniform_option_refs,
        take_calls,
        arms,
        rows_dead,
        loops,
        residual_sites,
        joins,
        segment_points,
        boundary_points,
        extras,
    ) = {
        let env = setup::BodyEnv {
            tcx, bwf, body, def_id, typing_env, cx: &cx, bindings, switches: &switches,
            constant_refs: &constant_refs, skipped_closure_returns: &skipped_closure_returns,
            rt_body: &rb.rt_body, drop_body: &rb.drop_body, wording_body,
            runs: &rb.runs, checked: &rb.checked, runtime_copies: &rb.runtime_copies,
            executes: &rb.executes, original_blocks: &rb.original_blocks,
            move_data: &move_data, drop_md: &drop_md, rt_md: &rt_md,
            moved_entry: &moved_entry, unassigned_entry: &unassigned_entry,
            rt_moved_entry: &rt_moved_entry, rt_must_moved_entry: &rt_must_moved_entry,
            rt_unassigned_entry: &rt_unassigned_entry, wording_moves: &wording_moves,
        };

        // Stage 2: Polonius analysis (tracked & untracked) and holder sets.
        let pol_init = polonius::collect_origins_and_untracked(&env);
        let mut pol_data = polonius::collect_loan_holders_any(&env, pol_init);
        nll_rows = pol_data.nll_rows.clone();

        // Stage 3: Tracked loans, untracked loans, activations, and borrow ends.
        let mut loans_data = loans::collect_tracked_loans(&env, &flags, &cols, &pol_data, &mut cursors);
        loans::collect_untracked_loans(&env, &flags, &cols, &pol_data, &mut loans_data);
        loans::collect_loan_ends_and_activations(&env, &pol_data, &mut loans_data, &mut cursors);

        // Stage 4: Direct holders, call write sources/chains, and drop/region holders.
        let (source_slots, stores) = holders::build_holder_stores(&env);
        let (direct, mut holders_data) = holders::collect_direct_holders_and_installations(&env, &pol_data, &mut loans_data, &source_slots, &stores);
        let writable_addresses = holders::collect_call_write_sources_and_stores(&env, &pol_data, &mut loans_data, &stores, &direct, &mut holders_data);
        holders::collect_call_holder_chains_and_reborrows(&env, &cols, &mut pol_data, &mut loans_data, &stores, &direct, &mut holders_data, &writable_addresses);
        holders::attach_drop_and_region_holders(&env, &cols, &pol_data, &mut loans_data, &source_slots, &stores, &direct, &mut holders_data, &mut cursors);

        // Stage 5: Per-holder ends, call-operand/variant holders, and drop-elaboration context.
        holder_ends::collect_per_holder_ends(&env, &cols, &pol_data, &mut loans_data, &source_slots, &stores, &direct, &holders_data, &mut cursors);
        let holder_ends = holder_ends::collect_call_operand_and_variant_holders(&env, &pol_data, &loans_data, &direct, &mut holders_data);
        let drop_ctx = holder_ends::DropCtx::new(&env, &cols);

        // Stage 6: Row statement and terminator events (moves, copies, inits, drops, scope ends).
        let mut events_data = events::collect_row_events(&env, &flags, &cols, &pol_data, &holders_data, &source_slots, &stores, &drop_ctx, &mut loans_data, &mut cursors);

        // Stage 7: State evaluation lookups and caches.
        let (mut lookups, mut caches) = state::prepare_state_eval(&env, &cols, &pol_data, &loans_data, &stores, &holders_data, &events_data, &mut cursors);

        // Stage 8: Arm boundaries/legs, per-row snapshots, loops, joins, segment points, and finalization.
        let evs = std::mem::take(&mut loans_data.evs);
        let mut scope_partials = std::mem::take(&mut events_data.scope_partials);
        let mut forward_edges = std::mem::take(&mut lookups.forward_edges);
        let mut scoped_entries = std::mem::take(&mut lookups.scoped_entries);
        let (arms, mut rows_dead, loops, residual_sites, joins, segment_points, boundary_points) = {
            let mut eval = state::StateEval {
                env: &env, flags: &flags, cols: &cols, pol_data: &pol_data, loans_data: &loans_data,
                source_slots: &source_slots, stores: &stores, direct: &direct, holders_data: &holders_data,
                drop_ctx: &drop_ctx, events_data: &events_data, lookups: &lookups,
                cursors: &mut cursors, caches: &mut caches,
            };
            let mut arms = legs_and_rows::collect_arm_boundaries_and_legs(&mut eval);
            let mut rows_dead = legs_and_rows::build_out_rows_and_dead_regions(&mut eval, &mut arms, evs, &mut scope_partials, &mut forward_edges, &mut scoped_entries, &mut notes);
            let loops = legs_and_rows::analyze_loop_boundaries(&mut eval, &mut arms, &mut rows_dead);
            let (residual_sites, joins) = legs_and_rows::collect_conditional_joins(&mut eval, &mut arms, &mut rows_dead.out_rows);
            let (segment_points, boundary_points) = legs_and_rows::collect_segment_and_boundary_points(&mut eval, &mut arms, &rows_dead, &joins);
            (arms, rows_dead, loops, residual_sites, joins, segment_points, boundary_points)
        };
        let extras = legs_and_rows::finalize_body_facts(
            &env, &mut pol_data, &mut loans_data, &stores, &direct, &mut holders_data,
            &mut events_data, &lookups, &arms, &mut rows_dead, &loops, &joins, &mut cursors.inscope,
        );
        let projected_columns: BTreeMap<PlaceId, String> = cols.columns.iter().chain(&cols.synth)
            .filter(|(_, slot, _)| !slot.projection.is_empty())
            .map(|(_, slot, name)| (PlaceId::new(tcx, *slot), name.clone())).collect();
        (
            projected_columns,
            pol_data.for_loops,
            pol_data.call_relationships,
            loans_data.loans,
            loans_data.closure_captures,
            loans_data.closure_capture_list,
            loans_data.binding_loans,
            loans_data.never_return_drops,
            holders_data.returned_reference_loans,
            holders_data.closure_result_loans,
            holders_data.payload_holders,
            holders_data.drop_holders,
            holder_ends.returned_operand_loans,
            holder_ends.variant_constructions,
            events_data,
            lookups.first_line,
            lookups.last_line,
            lookups.uniform_option_refs,
            lookups.take_calls,
            arms,
            rows_dead,
            loops,
            residual_sites,
            joins,
            segment_points,
            boundary_points,
            extras,
        )
    };
    let _ = &residual_sites;
    BodyFacts {
        cfgs: if cfg!(test) || super::claims::enabled() { super::claims::freeze(tcx, body) } else { Default::default() },
        claim_guards: arms.guard_edges.iter().map(|&(e,b,_)| (e,super::draw_model::branch_key(b))).collect(),
        nll_rows,
        borrowed_result: !regions_of(body.return_ty()).is_empty(),
        writes: events_data.writes,
        scope_ends: events_data.scope_ends,
        call_relationships,
        value_flow: extras.value_flow,
        segment_points,
        #[cfg(test)]
        synthetic_cleanup: events_data.synthetic_cleanup,
        row_plan_points: boundary_points,
        legs: arms.legs,
        leg_census: extras.leg_census,
        projected_columns,
        residual_drops: events_data.residual_drops,
        #[cfg(test)]
        skipped_residuals: residual_sites.into_iter().filter_map(|(site, runs)| (!runs).then_some(site)).collect(),
        drop_holders,
        short_circuit_branches: cols.short_circuit_branches,
        switches,
        bindings: cx.names.bindings.into(),
        returned_reference_loans,
        closure_result_loans,
        variant_constructions,
        returned_operand_loans,
        never_return_drops,
        effect_sites: rows_dead.effect_sites,
        drop_flags: events_data.drop_flags,
        drop_part_flags: events_data.drop_part_flags,
        emptied_box_drops: events_data.emptied_box_drops,
        temp_drop_inputs: events_data.temp_drop_inputs,
        constant_ref_holders: extras.constant_ref_holders,
        constructed_vecs: rows_dead.constructed_vecs,
        take_calls: take_calls.into_iter().map(|loc| body.source_info(loc).span.with_parent(None)).collect(),
        skipped_closure_returns,
        binding_sources: events_data.binding_sources,
        joins,
        loops,
        branch_entries: arms.branch_entries,
        arm_boundaries: arms.arm_boundaries,
        def_id,
        func,
        kind: if tcx.is_closure_like(def_id) { BodyKind::Closure } else { BodyKind::Fn },
        parent: tcx.is_closure_like(def_id).then(|| tcx.def_path_str(tcx.parent(def_id))),
        first_line,
        last_line,
        function_body_start: extras.function_body_start,
        vars,
        columns: cols.column_info,
        uniform_option_refs,
        loans,
        closure_captures,
        payload_holders,
        closure_capture_list,
        iterators: for_loops,
        binding_loans,
        rows: rows_dead.out_rows,
        temps: events_data.temps,
        notes,
        dead_lines: rows_dead.dead_lines,
        dead_regions: rows_dead.dead_regions,
        partly_dead: rows_dead.partly_dead,
        run_lines: rows_dead.run_lines,
        dead_blocks: rows_dead.dead_blocks,
        floor_exempt: cx.rows.floor_exempt.clone(),
        capture: cx.rows.capture.clone(),
        row_exit_paths: cx.rows.exit_site.iter().map(|(l, at)| (*l, BTreeSet::from([*at])))
            .chain(cx.rows.shared_exits.iter().map(|(l, ats)| (*l, ats.iter().map(|(_, at)| *at).collect()))).collect(),
        normal_end_dead: rows_dead.normal_end_dead,
        checked_joins: extras.checked_joins,
        let_else_stores: rows_dead.let_else_stores,
        dead_arms: rows_dead.dead_arms,
    }
}

/// The region variable a body's region is (after borrowck's renumbering).
fn region_vid(r: rustc_middle::ty::Region<'_>) -> Option<rustc_middle::ty::RegionVid> {
    match r.kind() {
        rustc_middle::ty::RegionKind::ReVar(v) => Some(v),
        _ => None,
    }
}

/// A call operand comes from an aggregate built while evaluating the
/// argument. Named sources already carried their references before the call.
fn operand_construction<'tcx>(
    body: &Body<'tcx>,
    runs: &BTreeSet<BasicBlock>,
    mut at: Location,
    mut place: Place<'tcx>,
) -> Option<Location> {
    let mut seen = BTreeSet::new();
    while place.as_local().is_some() && !body.local_decls[place.local].is_user_variable()
        && seen.insert((at, place.local))
    {
        let block = &body[at.block];
        for (i, stmt) in block.statements[..at.statement_index].iter().enumerate().rev() {
            match &stmt.kind {
                StatementKind::Assign(a) if a.0.local == place.local => {
                    if a.0 != place { return None; }
                    match &a.1 {
                        Rvalue::Use(op) => {
                            place = op.place()?;
                            if place.as_local().is_none() || body.local_decls[place.local].is_user_variable() { return None; }
                        }
                        Rvalue::Aggregate(..) | Rvalue::Repeat(..) => return Some(Location { statement_index: i, ..at }),
                        _ => return None,
                    }
                }
                StatementKind::StorageLive(l) | StatementKind::StorageDead(l) if *l == place.local => return None,
                _ => {}
            }
        }
        let mut predecessors = body.basic_blocks.predecessors()[at.block].iter().copied()
            .filter(|&bb| runs.contains(&bb) && super::rows::real_successor_blocks(body, bb).contains(&at.block));
        let prev = predecessors.next()?;
        if predecessors.next().is_some() { return None; }
        at = body.terminator_loc(prev);
        if matches!(body[prev].terminator().kind, TerminatorKind::Call { destination, .. } if destination == place) {
            return Some(at);
        }
    }
    None
}

/// Only standard, nonempty inputs establish that Vec::extend appends.
fn nonempty_extend_input<'tcx>(cx: &Cx<'_, 'tcx>, at: Location, input: Place<'tcx>) -> bool {
    let (tcx, body) = (cx.tcx, cx.body);
    let ty = decl_place_ty(tcx, body, input);
    if let TyKind::Array(_, len) = ty.builtin_deref(false).unwrap_or(ty).kind() {
        return len.try_to_target_usize(tcx).is_some_and(|n| n > 0);
    }
    if ty.ty_adt_def().is_some_and(|adt| tcx.is_diagnostic_item(rustc_span::sym::Option, adt.did()))
        && input.as_local().is_some_and(|local| !body.local_decls[local].is_user_variable()) {
        let assign = body[at.block].statements[..at.statement_index].iter().rev().find_map(|stmt| {
            let StatementKind::Assign(assign) = &stmt.kind else { return None };
            (assign.0.local == input.local).then_some(assign)
        });
        return assign.is_some_and(|assign| assign.0 == input && matches!(&assign.1,
            Rvalue::Aggregate(kind, operands) if operands.len() == 1
                && matches!(&**kind, AggregateKind::Adt(def, ..) if tcx.is_diagnostic_item(rustc_span::sym::Option, *def))));
    }
    #[expect(clippy::disallowed_methods, reason = "only tests membership among MIR destinations")]
    cx.vec_results.values().any(|(site, result)| {
        if *result != input { return false; }
        let TerminatorKind::Call { func, args, .. } = &body[site.block].terminator().kind else { return false };
        let Some((def, _)) = func.const_fn_def() else { return false };
        if tcx.is_diagnostic_item(rustc_span::Symbol::intern("vec_from_elem"), def) {
            args.get(1).and_then(|a| a.node.constant())
                .and_then(|c| c.const_.try_eval_target_usize(tcx, body.typing_env(tcx))).is_some_and(|n| n > 0)
        } else {
            // The other construction here is vec![element, ...].
            true
        }
    })
}

/// Follow the normal edge and direct transfers of a call's temporary
/// result until it reaches a user place.
fn call_result_store<'tcx>(cx: &Cx<'_, 'tcx>, mut value: Place<'tcx>, mut at: Location,
    writable_addresses: &[(Location, Place<'tcx>)],
) -> Option<(Place<'tcx>, Location)> {
    let mut seen = BTreeSet::new();
    loop {
        if !seen.insert(at) { return None; }
        let block = &cx.body.basic_blocks[at.block];
        for (idx, stmt) in block.statements.iter().enumerate().skip(at.statement_index) {
            match &stmt.kind {
                StatementKind::Assign(asg) => {
                    if matches!(asg.1, Rvalue::Ref(_, _, p) | Rvalue::RawPtr(_, p) if p.local == value.local) {
                        return None;
                    }
                    let loc = Location { block: at.block, statement_index: idx };
                    let suffix = |src: Place<'tcx>| {
                        (src.local == value.local).then(|| value.projection.strip_prefix(src.projection.as_slice())).flatten()
                    };
                    let next = match &asg.1 {
                        Rvalue::Use(op) => op.place().and_then(suffix).map(|rest| asg.0.project_deeper(rest, cx.tcx)),
                        Rvalue::Aggregate(kind, ops) => {
                            let ty = decl_place_ty(cx.tcx, cx.body, asg.0);
                            let mut targets = ops.iter_enumerated().filter_map(|(field, op)| {
                                let rest = suffix(op.place()?)?;
                                let fty = aggregate_field_ty(cx.tcx, kind, ty, field)?;
                                let mut dest = asg.0;
                                if let AggregateKind::Adt(def, variant, ..) = **kind {
                                    let def = cx.tcx.adt_def(def);
                                    if def.is_union() { return None; }
                                    if def.is_enum() {
                                        dest = dest.project_deeper(&[ProjectionElem::Downcast(Some(def.variant(variant).name), variant)], cx.tcx);
                                    }
                                }
                                Some(dest.project_deeper(&[ProjectionElem::Field(field, fty)], cx.tcx).project_deeper(rest, cx.tcx))
                            });
                            let first = targets.next();
                            if targets.next().is_some() { return None; }
                            first
                        }
                        _ => None,
                    };
                    if let Some(next) = next {
                        if cx.name(next).is_some() { return Some((next, loc)); }
                        value = next;
                    } else if asg.0.local == value.local {
                        return None;
                    }
                }
                StatementKind::StorageDead(local) if *local == value.local => return None,
                _ => {}
            }
        }
        match &block.terminator().kind {
            TerminatorKind::Goto { .. } => {}
            // An intermediate operand can itself be a call. On the normal
            // edge the saved result survives if that call neither uses it
            // nor can write to it through an address.
            TerminatorKind::Call { func, args, destination, target: Some(target), .. }
                if !destination.is_indirect() && destination.local != value.local
                    && func.place().is_none_or(|p| p.local != value.local)
                    && args.iter().all(|arg| arg.node.place().is_none_or(|p| p.local != value.local))
                    && writable_addresses.iter().all(|(_, p)| p.local != value.local) =>
            {
                at = Location { block: *target, statement_index: 0 };
                continue;
            }
            TerminatorKind::Drop { place, .. } if place.local != value.local => {}
            _ => return None,
        }
        let [next] = cx.r.real_succs(Location { block: at.block, statement_index: block.statements.len() })[..] else { return None };
        at = next;
    }
}

/// The type of `place`, with the region variables of its local's declared
/// type: a projection's own field type has fresh ones after borrowck's
/// renumbering, which no origin of the local is.
pub(super) fn decl_place_ty<'tcx>(tcx: TyCtxt<'tcx>, body: &Body<'tcx>, place: Place<'tcx>) -> rustc_middle::ty::Ty<'tcx> {
    let mut ty = body.local_decls[place.local].ty;
    let mut variant: Option<rustc_abi::VariantIdx> = None;
    for e in place.projection.iter() {
        ty = match e {
            ProjectionElem::Deref => ty.builtin_deref(true).unwrap_or(ty),
            ProjectionElem::Field(f, fty) => match ty.kind() {
                TyKind::Tuple(tys) => tys.get(f.index()).copied().unwrap_or(fty),
                TyKind::Adt(def, args) => {
                    let v = def.variant(variant.unwrap_or(rustc_abi::FIRST_VARIANT));
                    v.fields.get(f).map_or(fty, |fd| fd.ty(tcx, args))
                }
                _ => fty,
            },
            ProjectionElem::Index(_) | ProjectionElem::ConstantIndex { .. } => match ty.kind() {
                TyKind::Array(t, _) | TyKind::Slice(t) => *t,
                _ => ty,
            },
            ProjectionElem::Downcast(_, v) => {
                variant = Some(v);
                continue;
            }
            _ => ty,
        };
        variant = None;
    }
    ty
}

/// A constant reference's loan kind: `&mut` constants exist
/// (`const BUF: &mut [u8] = &mut [];`).
fn const_kind(ty: rustc_middle::ty::Ty<'_>) -> FactBorrowKind {
    if matches!(ty.kind(), TyKind::Ref(_, _, m) if m.is_mut()) { FactBorrowKind::Mut } else { FactBorrowKind::Shared }
}

/// The type of field `f` of an aggregate of kind `k` whose type is `ty`
/// (with `ty`'s region variables).
fn aggregate_field_ty<'tcx>(tcx: TyCtxt<'tcx>, k: &AggregateKind<'tcx>, ty: rustc_middle::ty::Ty<'tcx>, f: rustc_abi::FieldIdx) -> Option<rustc_middle::ty::Ty<'tcx>> {
    match (k, ty.kind()) {
        (AggregateKind::Tuple, TyKind::Tuple(tys)) => tys.get(f.index()).copied(),
        (AggregateKind::Adt(_, v, ..), TyKind::Adt(def, args)) => def.variant(*v).fields.get(f).map(|fd| fd.ty(tcx, args)),
        _ => None,
    }
}

/// The origins (region variables) a type has, in order.
fn regions_of(ty: rustc_middle::ty::Ty<'_>) -> Vec<Origin> {
    let mut out = Vec::new();
    for a in ty.walk() {
        if let rustc_middle::ty::GenericArgKind::Lifetime(r) = a.kind() {
            if let Some(v) = region_vid(r) {
                let o = Origin::from(v);
                if !out.contains(&o) {
                    out.push(o);
                }
            }
        }
    }
    out
}

/// The field paths of a struct or tuple value (`t.0`, `h.inner.r`) whose
/// types have one of `with`'s regions; empty for any other type, or when
/// the value as a whole is the only place that has one.
fn field_paths_with<'tcx>(tcx: TyCtxt<'tcx>, body: &Body<'tcx>, place: Place<'tcx>, with: &BTreeSet<Origin>, depth: usize, out: &mut Vec<PlaceId>) {
    let ty = place.ty(body, tcx).ty;
    let fields: Vec<(rustc_abi::FieldIdx, rustc_middle::ty::Ty<'tcx>)> = match ty.kind() {
        // (A struct of this crate: another crate's, `Box` among them, has
        // fields the source can't name.)
        TyKind::Adt(def, args) if def.is_struct() && def.did().is_local() => {
            def.non_enum_variant().fields.iter_enumerated().map(|(f, fd)| (f, fd.ty(tcx, args))).collect()
        }
        TyKind::Tuple(tys) => tys.iter().enumerate().map(|(i, t)| (rustc_abi::FieldIdx::from_usize(i), t)).collect(),
        _ => return,
    };
    let has = |t: rustc_middle::ty::Ty<'tcx>| {
        t.walk().any(|a| match a.kind() {
            rustc_middle::ty::GenericArgKind::Lifetime(r) => region_vid(r).is_some_and(|v| with.contains(&Origin::from(v))),
            _ => false,
        })
    };
    for (f, fty) in fields {
        if !has(fty) {
            continue;
        }
        let path = place.project_deeper(&[ProjectionElem::Field(f, fty)], tcx);
        let before = out.len();
        if depth < 3 {
            field_paths_with(tcx, body, path, with, depth + 1, out);
        }
        if out.len() == before {
            out.push(PlaceId::new(tcx, path));
        }
    }
}

/// `place` with a leading dereference of a MIR temporary replaced by the
/// user place the temporary refers to: `**_t` is `*gx` when the body's only
/// assignment of `_t` is `_t = &gx`; `*_t` is `*r` when it is `_t = copy r`.
pub(crate) fn resolve_temp_deref<'tcx>(tcx: TyCtxt<'tcx>, body: &Body<'tcx>, place: Place<'tcx>) -> Place<'tcx> {
    resolve_deref(tcx, body, place, false)
}

/// Follow single-assignment reference or raw-pointer locals when checking
/// writes. A mutable borrow or raw address of the pointer itself can
/// retarget it, so a unique direct assignment is insufficient in that case.
pub(super) fn resolve_write_deref<'tcx>(tcx: TyCtxt<'tcx>, body: &Body<'tcx>, place: Place<'tcx>) -> Place<'tcx> {
    resolve_deref(tcx, body, place, true)
}

fn resolve_deref<'tcx>(tcx: TyCtxt<'tcx>, body: &Body<'tcx>, place: Place<'tcx>, for_write: bool) -> Place<'tcx> {
    let mut place = place;
    for _ in 0..4 {
        if place.projection.first() != Some(&ProjectionElem::Deref)
            || (!for_write && body.local_decls[place.local].is_user_variable()
                && !(body.local_decls[place.local].is_ref_for_guard() && place.projection.len() > 1))
            || place.local == RETURN_PLACE || place.local.index() <= body.arg_count {
            return place;
        }
        if for_write && body.local_decls[place.local].ty.is_box() {
            return place;
        }
        let mut src: Option<Place<'tcx>> = None;
        let mut all_same = true;
        let mut n = 0;
        let guard_ref = !for_write && body.local_decls[place.local].is_ref_for_guard();
        for (block, data) in body.basic_blocks.iter_enumerated() {
            for (statement_index, st) in data.statements.iter().enumerate() {
                if let StatementKind::Assign(asg) = &st.kind {
                    if for_write && matches!(asg.1, Rvalue::Ref(_, BorrowKind::Mut { .. }, p) | Rvalue::RawPtr(_, p)
                        if p.local == place.local && p.projection.is_empty())
                    {
                        let init = Location { block, statement_index };
                        if !matches!(asg.1, Rvalue::Ref(..)) || asg.0.as_local().is_none_or(|alias|
                            reference_slot_can_change(body, alias, init)) {
                            return place;
                        }
                    }
                    if asg.0.local == place.local && (!for_write || !asg.0.is_indirect()) {
                        n += 1;
                        if !asg.0.projection.is_empty() {
                            return place;
                        }
                        let this = match &asg.1 {
                            // `*_t` of `_t = &P` is P.
                            Rvalue::Ref(_, _, p) => Some(*p),
                            Rvalue::RawPtr(_, p) if for_write => Some(*p),
                            // `*_t` of `_t = copy r` is `*r`.
                            Rvalue::Use(Operand::Copy(p) | Operand::Move(p)) => Some(tcx.mk_place_deref(*p)),
                            _ => None,
                        };
                        if n == 1 {
                            src = this;
                        } else if src != this {
                            all_same = false;
                        }
                    }
                }
            }
            if let TerminatorKind::Call { destination, .. } = &data.terminator().kind {
                if destination.local == place.local && (!for_write || !destination.is_indirect()) {
                    return place;
                }
            }
        }
        let Some(base) = src.filter(|_| n == 1 || (guard_ref && n > 1 && all_same)) else { return place };
        let mut proj: Vec<_> = base.projection.iter().collect();
        proj.extend(place.projection.iter().skip(1));
        place = Place { local: base.local, projection: tcx.mk_place_elems(&proj) };
    }
    place
}

/// A borrow of a reference slot can only change its stored pointer by
/// writing through the first dereference or by passing that address on.
/// Uses through two dereferences reach the referent instead.
fn reference_slot_can_change(body: &Body<'_>, alias: Local, init: Location) -> bool {
    use rustc_middle::mir::visit::{MutatingUseContext, NonMutatingUseContext, PlaceContext, Visitor};
    struct Uses {
        alias: Local,
        init: Location,
        can_change: bool,
    }
    impl<'tcx> Visitor<'tcx> for Uses {
        fn visit_place(&mut self, place: &Place<'tcx>, context: PlaceContext, loc: Location) {
            if place.local != self.alias || matches!(context, PlaceContext::NonUse(_)) {
                return;
            }
            let reads_only = matches!(context, PlaceContext::NonMutatingUse(
                NonMutatingUseContext::Inspect | NonMutatingUseContext::PlaceMention | NonMutatingUseContext::FakeBorrow
            ));
            let defines_alias = loc == self.init && matches!(context, PlaceContext::MutatingUse(MutatingUseContext::Store));
            if !reads_only && !defines_alias
                && !place.projection.starts_with(&[ProjectionElem::Deref, ProjectionElem::Deref])
            {
                self.can_change = true;
            }
        }
    }
    let mut uses = Uses { alias, init, can_change: false };
    uses.visit_body(body);
    uses.can_change
}


#[cfg(test)]
mod owner_segment_tests {
    use super::*;

    #[test]
    fn compiler_edge_snapshots_preserve_the_selected_path() {
        struct Check;

        impl rustc_driver::Callbacks for Check {
            fn config(&mut self, config: &mut rustc_interface::Config) {
                config.override_queries = Some(crate::portable::override_queries);
            }

            fn after_analysis<'tcx>(
                &mut self, _: &rustc_interface::interface::Compiler, tcx: TyCtxt<'tcx>,
            ) -> rustc_driver::Compilation {
                let bindings = crate::expr_visitor_utils::BindingNameCache::new();
                let facts = crate::facts::collect_crate(tcx, &|_| true, &bindings);
                assert!(facts.errors.is_empty(), "{:?}", facts.errors);
                let body = |name| facts.bodies.iter().find(|body| body.func == name).unwrap();
                let split = body("same_row_successor");
                let (left, right) = split.rows.iter().flat_map(|row| &row.facts).filter_map(|event| {
                    let Fact::BorrowEnd { lender, .. } = &event.fact else { return None };
                    let from = event.occurrence.at;
                    let to = event.occurrence.successor?;
                    let mir = &crate::portable::get_body_with_borrowck_facts(
                        tcx, split.def_id.expect_local()).body;
                    (from == mir.terminator_loc(from.block)
                        && matches!(mir[from.block].terminator().kind, TerminatorKind::SwitchInt { .. }))
                        .then_some((lender.as_str(), SegmentPoint::Edge { from, to }))
                }).fold((None, None), |(left, right), (ended, point)| match ended {
                    "left" => (left, Some(point)),
                    "right" => (Some(point), right),
                    _ => (left, right),
                });
                // The two successors use different references. Putting
                // left's only use on the same row as the switch does not
                // free left on that successor.
                for (point, lent, free, holder) in [
                    (left.unwrap(), "left", "right", "l"),
                    (right.unwrap(), "right", "left", "r"),
                ] {
                    let state = &split.segment_points[&point];
                    let [loan] = state.lent[lent].as_slice() else { panic!("expected one loan of {lent}") };
                    assert_eq!(loan.kind, LentKind::Mut);
                    assert!(!state.lent.get(free).is_some_and(|loans| !loans.is_empty()));
                    assert_eq!(state.holds[holder], [loan.loan]);
                }

                // The pair's a field was moved on one path. The other
                // path still owns it. Only the merged continuation is mixed.
                let moved = body("partial_move_edge");
                let arm_join = moved.arm_boundaries.values().find(|arms| {
                    arms.get(&0).and_then(|arm| arm.join.as_ref())
                        .is_some_and(|join| join.state.get("pair.a") == Some(&"moved"))
                    && arms.get(&1).is_some_and(|arm| arm.join.is_some())
                }).expect("the outer conditional has joins for both arms");
                let moved_arm = arm_join[&0].join.as_ref().unwrap();
                assert_eq!(moved_arm.parts["pair"].moved, ["pair.a"]);
                assert_eq!(arm_join[&1].join.as_ref().unwrap().state["pair.a"], "own");
                assert!(moved.joins.values().any(|join| join.state.state.get("pair.a") == Some(&"maybe")));
                rustc_driver::Compilation::Stop
            }
        }

        let sysroot = std::process::Command::new("rustc").args(["--print", "sysroot"])
            .output().expect("locate the pinned compiler sysroot");
        assert!(sysroot.status.success());
        let sysroot = std::str::from_utf8(&sysroot.stdout).unwrap().trim();
        let fixture = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/p4_owner_segments_review.rs");
        let args = ["rustc", "--sysroot", sysroot, "--edition=2024", "--crate-type=lib", "--emit=metadata",
            "-Zmir-opt-level=0", "-Zmaximal-hir-to-mir-coverage", fixture];
        rustc_driver::run_compiler(&args.map(str::to_owned), &mut Check);
    }
}

/// A Box type whose payload has a nonzero size: it owns a heap allocation
/// (a zero-sized payload has none, #1608). False for any other type, and
/// where the layout isn't known (a generic payload).
pub(crate) fn box_allocates<'tcx>(tcx: rustc_middle::ty::TyCtxt<'tcx>, typing_env: rustc_middle::ty::TypingEnv<'tcx>, ty: rustc_middle::ty::Ty<'tcx>) -> bool {
    ty.boxed_ty().is_some_and(|ty| {
        let ty = tcx.erase_and_anonymize_regions(ty);
        tcx.layout_of(typing_env.as_query_input(ty)).is_ok_and(|layout| layout.size.bytes() != 0)
    })
}

/// K3/K10 (lfG1): the locals whose value may refer to constant data, a
/// promoted or static reference (`"xyz"`, `&0`), which no loan records: a
/// constant reference operand, a call given one (its result may return it:
/// `longest(a, "xyz")`, `o.unwrap_or(&0)`), a copy, move or aggregate of
/// such a value, or a reborrow through one. Only locals whose type has a
/// region can refer to anything. Flow-insensitive: it errs toward "may".
fn constant_ref_locals<'tcx>(body: &Body<'tcx>) -> BTreeSet<Local> {
    use rustc_middle::ty::TypeVisitableExt;
    let mut tainted = BTreeSet::new();
    let refers = |local: Local| body.local_decls[local].ty.has_free_regions() || body.local_decls[local].ty.has_erased_regions();
    loop {
        let before = tainted.len();
        let op = |op: &Operand<'tcx>, tainted: &BTreeSet<Local>| match op {
            Operand::Constant(c) => c.ty().has_free_regions() || c.ty().has_erased_regions() || c.ty().is_ref(),
            Operand::Copy(p) | Operand::Move(p) => tainted.contains(&p.local),
            _ => false,
        };
        for data in body.basic_blocks.iter() {
            for stmt in &data.statements {
                let StatementKind::Assign(assign) = &stmt.kind else { continue };
                let (place, rvalue) = &**assign;
                let from = match rvalue {
                    Rvalue::Use(o) | Rvalue::Cast(_, o, _) | Rvalue::Repeat(o, _) => op(o, &tainted),
                    Rvalue::Aggregate(_, ops) => ops.iter().any(|o| op(o, &tainted)),
                    Rvalue::Ref(_, _, p) | Rvalue::RawPtr(_, p) => p.projection.iter().any(|e| matches!(e, ProjectionElem::Deref)) && tainted.contains(&p.local),
                    _ => false,
                };
                if from && refers(place.local) { tainted.insert(place.local); }
            }
            if let TerminatorKind::Call { args, destination, .. } = &data.terminator().kind {
                if args.iter().any(|a| op(&a.node, &tainted)) && refers(destination.local) { tainted.insert(destination.local); }
            }
        }
        if tainted.len() == before { break; }
    }
    tainted
}

/// CR13: `place` is reached through the dereference of a raw pointer.
fn through_raw_pointer<'tcx>(tcx: TyCtxt<'tcx>, body: &Body<'tcx>, place: Place<'tcx>) -> bool {
    place.iter_projections().any(|(base, step)| step == ProjectionElem::Deref && base.ty(body, tcx).ty.is_raw_ptr())
}

/// CR12: for each two-phase loan (`LoanInfo::reserved_uses`), the uses of
/// its place (the same MIR local) at locations its issue dominates and its
/// activation doesn't, i.e. while it is only reserved: the other loans
/// taken there, and plain reads (a copy or move operand of that local).
/// #1717: where the reference the loan goes through (`q` of `&mut *q`,
/// `h.r` of `&mut *h.r`) is assigned there, `q.push({ q = &mut b; q.len() })`,
/// that store is `LoanInfo::reserved_repoint` and only the uses before it
/// are of the reserved place: later ones go through the new reference.
fn reserved_uses<'tcx>(body: &Body<'tcx>, activation: &BTreeMap<usize, Location>, places: &BTreeMap<usize, Place<'tcx>>, loans: &mut [LoanInfo]) {
    let doms = body.basic_blocks.dominators();
    let within = |issue: Location, act: Location, at: Location| at != issue && issue.dominates(at, doms) && !act.dominates(at, doms);
    let reserved: Vec<(usize, Location, Location, Local)> = loans.iter().filter(|l| l.two_phase)
        .filter_map(|l| Some((l.loan, l.issue?, *activation.get(&l.loan)?, l.lender_local?))).collect();
    for (id, issue, act, local) in reserved {
        let in_window = |f: &dyn Fn(&Place<'tcx>, &Rvalue<'tcx>) -> bool| body.basic_blocks.iter_enumerated()
            .flat_map(|(bb, data)| data.statements.iter().enumerate().filter_map(move |(i, st)| match &st.kind {
                StatementKind::Assign(a) => Some((Location { block: bb, statement_index: i }, a)),
                _ => None,
            }))
            .filter(|(at, a)| within(issue, act, *at) && f(&a.0, &a.1)).map(|(at, _)| at).collect::<Vec<Location>>();
        // (The reference the borrowed place is reached through: its
        // prefix before the last `Deref`. A store to it, or to a place it
        // is part of, gives it a new reference; a store through a `Deref`
        // doesn't.)
        let reference = places.get(&id).and_then(|bp| bp.projection.iter().rposition(|p| matches!(p, ProjectionElem::Deref))
            .map(|i| &bp.projection[..i]));
        // (The first such store: one no other dominates.)
        // (Elements compared without their types, whose regions borrowck
        // numbers apart: `_7.0` stored to and `*(_7.0)` borrowed.)
        let same = |a: &rustc_middle::mir::PlaceElem<'tcx>, b: &rustc_middle::mir::PlaceElem<'tcx>| match (a, b) {
            (ProjectionElem::Field(i, _), ProjectionElem::Field(j, _)) => i == j,
            (ProjectionElem::Downcast(_, v), ProjectionElem::Downcast(_, w)) => v == w,
            _ => a == b,
        };
        let stores = reference.map(|r| in_window(&|lhs, _| lhs.local == local && lhs.projection.len() <= r.len()
            && lhs.projection.iter().zip(r).all(|(a, b)| same(&a, b))
            && !lhs.projection.iter().any(|p| matches!(p, ProjectionElem::Deref)))).unwrap_or_default();
        let repoint = stores.iter().copied().find(|&p| !stores.iter().any(|&o| o != p && o.dominates(p, doms)));
        let before = |at: Location| repoint.is_none_or(|p| at != p && !p.dominates(at, doms));
        let during: Vec<usize> = loans.iter().filter(|o| o.loan != id && o.lender_local == Some(local) && o.source != LoanSource::Caller)
            .filter(|o| o.issue.is_some_and(|at| within(issue, act, at) && before(at))).map(|o| o.loan).collect();
        let read = in_window(&|_, rv| reads_local(rv, local)).into_iter().any(before);
        // (r57k3 B4: the arguments run code while the borrow is only
        // reserved, a call, a branch or another borrow, `v.push(r.len())`,
        // `v.push(k())`, `v.push(match o { .. })`: code there may still
        // read the place, as the borrow checker allows, so the lend is a
        // reservation, never "can't be used". A window that only moves
        // operands, `v.push(1)`, `v.push(x)`, has no such code.)
        let runs_code = body.basic_blocks.iter_enumerated().any(|(bb, data)| {
            let at = Location { block: bb, statement_index: data.statements.len() };
            !matches!(data.terminator().kind, TerminatorKind::Goto { .. }) && within(issue, act, at)
        }) || loans.iter().any(|o| o.loan != id && o.issue.is_some_and(|at| within(issue, act, at)));
        if !during.is_empty() || read || repoint.is_some() || runs_code {
            if let Some(l) = loans.iter_mut().find(|l| l.loan == id) {
                l.reserved_uses = Some(during);
                l.reserved_repoint = repoint;
            }
        }
    }
}

/// An rvalue that copies or moves out of `local` (or a place under it).
fn reads_local(rv: &Rvalue<'_>, local: Local) -> bool {
    let op = |o: &Operand<'_>| matches!(o, Operand::Copy(p) | Operand::Move(p) if p.local == local);
    match rv {
        Rvalue::Use(o) | Rvalue::Repeat(o, _) | Rvalue::Cast(_, o, _) | Rvalue::UnaryOp(_, o) => op(o),
        Rvalue::BinaryOp(_, b) => op(&b.0) || op(&b.1),
        Rvalue::Aggregate(_, ops) => ops.iter().any(op),
        Rvalue::Discriminant(p) | Rvalue::CopyForDeref(p) => p.local == local,
        _ => false,
    }
}
