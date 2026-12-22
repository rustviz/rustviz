//! Effects whose values have no column: closure environments and RefMut guards.
//! These adapters retain MIR identity until a proven source column is selected.
use crate::row_space::RowOf;
use std::collections::{BTreeMap, BTreeSet};

use rustc_middle::mir::{Body, Location, Operand, Place, ProjectionElem, Rvalue, StatementKind, TerminatorKind};
use rustc_middle::ty::{TyCtxt, TyKind};
use rustc_span::Symbol;
use rustc_utils::BodyExt;

use super::{BodyFacts, DropRoute, Fact, TempValue};
use super::call_relationships::CallKind;
use crate::svg_generator::data::CapturedFate;

#[derive(Default)]
pub(crate) struct TeachingEffects {
    /// A value a closure captures by move, by its source and row: what the
    /// closure is (its name, or the call it is passed to, and whether it is
    /// passed), and, for one passed to a call, when the value is dropped
    /// (bkfix3, c13_04).
    pub captures: BTreeMap<(String, usize), (String, bool, Option<CapturedDrop>)>,
    /// The same for a Copy value a `move` closure captures (a copy).
    pub copy_captures: BTreeMap<(String, usize), (String, bool)>,
    /// A closure called by value: each by-value capture's fate in the
    /// call, and when the call starts (lfQ: `AfterArguments` when the
    /// closure is moved out before an argument that can leave, `f(x?)`).
    pub bypassable: BTreeSet<Location>,
    pub calls: BTreeMap<(String, usize), (Vec<CapturedFate>, crate::svg_generator::data::CallTiming)>,
    /// lfQ: a binding moved out as the callee of a written call that never
    /// starts, because an argument diverges (`f(return)`): by name and row.
    pub never_calls: BTreeSet<(String, usize)>,
    /// A write in a closure's body to a place it captures: the captured
    /// variable's column, the row, how, and the place written as the
    /// closure's code names it (`*h.r`).
    pub writes: BTreeSet<(String, usize, CaptureWrite, String)>,
    pub guards: BTreeSet<(String, usize, GuardEffect)>,
    /// The MIR TempDrop occurrences behind the guard drops above: the
    /// RefCell's column and row that state each.
    pub guard_drops: BTreeMap<Location, (String, usize)>,
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum CaptureWrite { Value, Reference, ThroughValue,
    /// clfix1 class 4: through a reference stored in what the closure
    /// captured by reference (`*h.r += 1` with `h` captured): the write
    /// changes what that reference points to, not the captured place.
    ThroughCapturedReference }

/// bkfix3 (c13_04): when a value moved into a closure that is passed to a
/// call is dropped. The closure's body never takes it out (`moves_out_of`), and its type
/// needs drop, so it is dropped with the closure: `OnSpawnedThread` where
/// the call is `std::thread::spawn` (or a scope's `spawn`), which runs the
/// closure on the new thread and drops it there when it finishes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum CapturedDrop { WithClosure, OnSpawnedThread }

/// fubatch1 item 6 (merged with bkfix3): whether a closure body keeps its
/// by-value capture `alias` (an environment field) until the closure is
/// dropped: its type needs drop, and every use of it in the body only reads
/// it (a copy, a shared borrow of a type without interior mutability) or
/// lends it mutably to a call of another crate that can't take it out: one
/// whose result can't hold the borrowed type (`Vec::push`, `String::push_str`;
/// not `mem::take`, `mem::replace`, `Option::take`) and that gets no other
/// `&mut` of it (`mem::swap`). Anything else, a move, a write, a drop in
/// the body, a call of this crate's own function, says nothing.
fn capture_kept<'tcx>(tcx: TyCtxt<'tcx>, child: &Body<'tcx>, alias: Place<'tcx>) -> bool {
    use rustc_middle::mir::BorrowKind;
    let env = child.typing_env(tcx);
    let erase = |ty| tcx.erase_and_anonymize_regions(ty);
    if !erase(alias.ty(child, tcx).ty).needs_drop(tcx, env) { return false; }
    let under = |p: Place<'tcx>| super::places::place_under(p, alias)
        && !p.projection[alias.projection.len()..].contains(&ProjectionElem::Deref);
    // The temporaries holding a `&mut` of the capture, and each one's pointee type.
    let mut lent: BTreeMap<rustc_middle::mir::Local, rustc_middle::ty::Ty<'tcx>> = BTreeMap::new();
    let blocks: Vec<_> = child.basic_blocks.iter().filter(|b| !b.is_cleanup).collect();
    // (Reborrows of a lent temporary, `&mut (*_t)`, are lent too: to a fixed point.)
    let mut changed = true;
    while changed {
        changed = false;
        for data in &blocks {
            for stmt in &data.statements {
                let StatementKind::Assign(a) = &stmt.kind else { continue };
                let Rvalue::Ref(_, BorrowKind::Mut { .. }, p) = a.1 else { continue };
                let through_lent = p.projection.first() == Some(&ProjectionElem::Deref) && lent.contains_key(&p.local);
                if (under(p) || through_lent) && a.0.projection.is_empty() && !lent.contains_key(&a.0.local) {
                    lent.insert(a.0.local, erase(p.ty(child, tcx).ty));
                    changed = true;
                }
            }
        }
    }
    let mentions = |op: &Operand<'tcx>| op.place().is_some_and(|p| under(p) || lent.contains_key(&p.local));
    for data in &blocks {
        for stmt in &data.statements {
            match &stmt.kind {
                StatementKind::Assign(a) => {
                    if under(a.0) { return false; }
                    if lent.contains_key(&a.0.local) && a.0.projection.is_empty() { continue; }
                    match &a.1 {
                        Rvalue::Use(Operand::Move(p)) if under(*p) => return false,
                        Rvalue::Use(Operand::Move(p) | Operand::Copy(p)) if lent.contains_key(&p.local) => return false,
                        Rvalue::Ref(_, BorrowKind::Shared, p) if under(*p)
                            && !crate::facts::type_parts::is_freeze(tcx, env, erase(p.ty(child, tcx).ty)) => return false,
                        Rvalue::Ref(_, BorrowKind::Mut { .. }, p) if under(*p) => return false,
                        Rvalue::Aggregate(_, ops) if ops.iter().any(|op| matches!(op, Operand::Move(p) if under(*p)) || mentions(op) && op.place().is_some_and(|p| lent.contains_key(&p.local))) => return false,
                        Rvalue::RawPtr(_, p) if under(*p) => return false,
                        _ => {}
                    }
                }
                StatementKind::SetDiscriminant { place, .. } if under(**place) => return false,
                _ => {}
            }
        }
        match &data.terminator().kind {
            // (The environment's own drop at the end of a by-value call's
            // body, `drop(_1)`, is the closure being dropped: that is the
            // drop this states. A drop of the capture alone is not.)
            TerminatorKind::Drop { place, .. } if under(*place) && place.projection.len() > alias.projection.len() => return false,
            TerminatorKind::Call { func, args, destination, .. } => {
                if under(*destination) { return false; }
                if args.iter().any(|a| matches!(&a.node, Operand::Move(p) if under(*p))) { return false; }
                let pointees: Vec<_> = args.iter().filter_map(|a| a.node.place()).filter_map(|p| lent.get(&p.local)).collect();
                if pointees.is_empty() { continue; }
                let Some((def, generic)) = func.const_fn_def() else { return false };
                if def.is_local() { return false; }
                let sig = tcx.instantiate_bound_regions_with_erased(tcx.fn_sig(def).instantiate(tcx, generic).skip_norm_wip());
                let output = erase(sig.output());
                let mutable_inputs = sig.inputs().iter().filter(|t| t.is_mutable_ptr()).count();
                if mutable_inputs > 1 || pointees.iter().any(|&&ty| output.walk().any(|g| g.as_type() == Some(ty))) { return false; }
            }
            TerminatorKind::InlineAsm { .. } => return false,
            _ => {}
        }
    }
    true
}

/// `std::thread::spawn`, or `spawn` on a `std::thread::Scope`: the closure
/// runs on a new thread.
fn spawns_thread(tcx: TyCtxt<'_>, def: rustc_hir::def_id::DefId) -> bool {
    !def.is_local() && tcx.crate_name(def.krate).as_str() == "std" && tcx.item_name(def).as_str() == "spawn"
        && (tcx.impl_of_assoc(def).is_none() && tcx.def_path_str(def).starts_with("std::thread::")
            || tcx.impl_of_assoc(def).and_then(|i| tcx.type_of(i).skip_binder().ty_adt_def())
                .is_some_and(|adt| tcx.def_path_str(adt.did()).starts_with("std::thread::") && tcx.item_name(adt.did()).as_str() == "Scope"))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum GuardEffect { Write, Drop, ConditionalDrop }

/// A unique reaching definition, stopping at merges and writes to the slot.
/// No line proximity, local-number ordering, or source spelling is evidence.
fn definition<'tcx>(body: &Body<'tcx>, at: Location, place: Place<'tcx>) -> Option<Location> {
    place.as_local()?;
    definition_from(body, at, place, &mut BTreeSet::new())
}

/// The one assignment to `place` that reaches `at`, walking back through
/// predecessors (lfQ: through several, as a `?` in the arguments makes,
/// when every one of them reaches the same assignment).
fn definition_from<'tcx>(body: &Body<'tcx>, mut at: Location, place: Place<'tcx>, seen: &mut BTreeSet<rustc_middle::mir::BasicBlock>) -> Option<Location> {
    while seen.insert(at.block) {
        for (i, stmt) in body[at.block].statements[..at.statement_index].iter().enumerate().rev() {
            match &stmt.kind {
                StatementKind::Assign(a) if a.0.local == place.local && !a.0.is_indirect() =>
                    return (a.0 == place).then_some(Location { block: at.block, statement_index: i }),
                StatementKind::StorageDead(l) | StatementKind::StorageLive(l) if *l == place.local => return None,
                _ => {}
            }
        }
        let preds = crate::facts::graph::incoming(body, at.block).to_vec();
        if let [first, rest @ ..] = preds.as_slice() {
            if !rest.is_empty() {
                let mut found = None;
                for &pred in preds.iter() {
                    let def = definition_step(body, pred, at.block, place, seen)?;
                    if found.is_some_and(|f| f != def) { return None; }
                    found = Some(def);
                }
                return found;
            }
            let pred = *first;
            let term = body[pred].terminator();
            if let TerminatorKind::Call { destination, target: Some(target), .. } = term.kind {
                if target != at.block { return None; }
                if destination.local == place.local {
                    return (destination == place).then_some(body.terminator_loc(pred));
                }
            }
            if body[pred].is_cleanup { return None; }
            at = body.terminator_loc(pred);
        } else { return None; }
    }
    None
}

/// `definition_from` entered from predecessor `pred` of `block`.
fn definition_step<'tcx>(body: &Body<'tcx>, pred: rustc_middle::mir::BasicBlock, block: rustc_middle::mir::BasicBlock, place: Place<'tcx>,
    seen: &mut BTreeSet<rustc_middle::mir::BasicBlock>) -> Option<Location> {
    if body[pred].is_cleanup { return None; }
    if let TerminatorKind::Call { destination, target: Some(target), .. } = body[pred].terminator().kind {
        if target != block { return None; }
        if destination.local == place.local {
            return (destination == place).then_some(body.terminator_loc(pred));
        }
    }
    // (A block already walked on another path: its answer is that path's.)
    let mut own = seen.clone();
    definition_from(body, body.terminator_loc(pred), place, &mut own)
}

/// Trace a receiver through references and the language's Deref protocol.
/// An opaque call never supplies a guessed lender.
fn receiver_column<'tcx>(tcx: TyCtxt<'tcx>, body: &Body<'tcx>, names: &super::places::Names<'tcx>,
    mut at: Location, mut place: Place<'tcx>, root: bool,
) -> Option<String> {
    let mut seen = std::collections::HashSet::new();
    while seen.insert((at, place)) {
        if let Some((name, _, _)) = names.root(place) {
            return if root { Some(name) } else { names.name(tcx, body, place) };
        }
        if place.projection.first() == Some(&ProjectionElem::Deref) {
            place = Place::from(place.local);
        }
        at = definition(body, at, place)?;
        let data = &body[at.block];
        if let Some(stmt) = data.statements.get(at.statement_index) {
            let StatementKind::Assign(a) = &stmt.kind else { return None };
            place = match a.1 {
                Rvalue::Ref(_, _, p) | Rvalue::Use(Operand::Move(p) | Operand::Copy(p)) => p,
                _ => return None,
            };
        } else {
            let TerminatorKind::Call { func, args, .. } = &data.terminator().kind else { return None };
            let (def, _) = func.const_fn_def()?;
            if !tcx.trait_of_assoc(def).is_some_and(|id|
                Some(id) == tcx.lang_items().deref_trait() || Some(id) == tcx.lang_items().deref_mut_trait())
            { return None; }
            place = args.first()?.node.place()?;
        }
    }
    None
}

fn is_refmut(tcx: TyCtxt<'_>, ty: rustc_middle::ty::Ty<'_>) -> bool {
    ty.ty_adt_def().is_some_and(|def| tcx.is_diagnostic_item(Symbol::intern("RefCellRefMut"), def.did()))
}

pub(crate) fn collect<'tcx>(
    tcx: TyCtxt<'tcx>,
    body: &Body<'tcx>,
    facts: &BodyFacts,
    bindings: &crate::expr_visitor_utils::BindingNameCache,
) -> TeachingEffects {
    let mut out = TeachingEffects::default();
    let names = super::places::Names::new(tcx, body, bindings);
    let row = |at| tcx.row_of(body.source_info(at).span.source_callsite()).0;
    for cap in &facts.call_relationships.captures {
        let Some(source) = &cap.source else { continue };
        let StatementKind::Assign(aggregate) = &body[cap.aggregate.block].statements[cap.aggregate.statement_index].kind else { continue };
        let target = names.name(tcx, body, aggregate.0).map(|n| (n, false, false)).or_else(|| {
            body.basic_blocks.iter_enumerated().find_map(|(bb, data)| {
                if data.is_cleanup { return None; }
                let TerminatorKind::Call { func, args, fn_span, .. } = &data.terminator().kind else { return None };
                let at = body.terminator_loc(bb);
                if !args.iter().filter_map(|a| a.node.place()).any(|p| definition(body, at, p) == Some(cap.aggregate)) { return None; }
                // An inline closure invoked immediately (`(move || drop(s))()`)
                // is the receiver of `FnOnce::call_once` (`args[0]`): `s` is
                // captured by that closure itself, never "passed to call_once".
                let is_self_call = crate::facts::draw_model::call_protocol(tcx, func) == Some("closure-call")
                    && args.first().and_then(|a| a.node.place()).is_some_and(|p| definition(body, at, p) == Some(cap.aggregate));
                if is_self_call {
                    let sm = tcx.sess.source_map();
                    let label = if let rustc_hir::Node::Expr(e) = tcx.hir_node(body.location_to_hir_id(at)) {
                        if let rustc_hir::ExprKind::Call(callee, _) = &e.kind {
                            sm.span_to_snippet(callee.span).ok().map(|s| s.trim().to_owned())
                        } else { None }
                    } else { None };
                    return Some((label.unwrap_or_else(|| "the closure".to_owned()), false, false));
                }
                // (nfix1: the callee as written, D17's name, never its full
                // path, `std::collections::hash_map::Entry::<'a, K, V,
                // A>::or_insert_with`.)
                let spawned = func.const_fn_def().is_some_and(|(def, _)| spawns_thread(tcx, def));
                Some((crate::facts::draw_model::callee_name(tcx, func, *fn_span)?, true, spawned))
            })
        });
        let child = cap.closure.as_local().map(|id| &crate::portable::get_body_with_borrowck_facts(tcx, id).body);
        let child_names = child.map(|child| super::places::Names::new(tcx, child, bindings));
        if let Some((name, passed, spawned)) = target {
            match cap.transfer {
                super::call_relationships::CaptureTransfer::Move => {
                    // (A value its type says needs drop, that the closure's
                    // body never moves out: it goes with the closure.)
                    let needs_drop = match aggregate.0.ty(body, tcx).ty.kind() {
                        TyKind::Closure(_, args) => args.as_closure().upvar_tys().get(cap.field).is_some_and(|t| t.needs_drop(tcx, body.typing_env(tcx))),
                        _ => false,
                    };
                    let kept = child.zip(child_names.as_ref()).is_some_and(|(child, child_names)| {
                        let aliases: Vec<Place<'_>> = child_names.aliases.iter().filter(|(alias, _, kind)| *kind == super::places::Capture::ByValue
                            && alias.projection.iter().find_map(|p| match p {
                                ProjectionElem::Field(f, _) => Some(f.index()), _ => None,
                            }) == Some(cap.field)).map(|(alias, _, _)| *alias).collect();
                        !aliases.is_empty() && aliases.iter().all(|a| capture_kept(tcx, child, *a))
                    });
                    let dropped = (passed && needs_drop && kept).then_some(if spawned { CapturedDrop::OnSpawnedThread } else { CapturedDrop::WithClosure });
                    out.captures.insert((source.clone(), cap.row), (name, passed, dropped));
                }
                super::call_relationships::CaptureTransfer::Copy => { out.copy_captures.insert((source.clone(), cap.row), (name, passed)); }
                _ => {}
            }
        }
        let (Some(child), Some(child_names)) = (child, child_names) else { continue };
        for (alias, _, kind) in &child_names.aliases {
            // The environment field is the upvar index, not a source name.
            if !alias.projection.iter().find_map(|p| match p {
                ProjectionElem::Field(f, _) => Some(f.index()), _ => None,
            }).is_some_and(|f| f == cap.field) { continue; }
            for data in child.basic_blocks.iter().filter(|b| !b.is_cleanup) {
                for stmt in &data.statements {
                    let StatementKind::Assign(a) = &stmt.kind else { continue };
                    if !super::places::place_under(a.0, *alias) { continue; }
                    let line = tcx.row_of(stmt.source_info.span.source_callsite()).0;
                    // A one-line closure shares its creation row. State its body
                    // condition explicitly; never claim the write runs at capture.
                    let through = a.0.projection[alias.projection.len()..].contains(&ProjectionElem::Deref);
                    let how = if *kind != super::places::Capture::ByValue {
                        if through { CaptureWrite::ThroughCapturedReference } else { CaptureWrite::Reference }
                    }
                        else if through { CaptureWrite::ThroughValue }
                        else { CaptureWrite::Value };
                    let written = child_names.name(tcx, child, a.0).unwrap_or_default();
                    out.writes.insert((source.clone(), line, how, written));
                }
            }
        }
    }
    for call in &facts.call_relationships.calls {
        if call.kind != CallKind::FnOnce { continue; }
        let TerminatorKind::Call { args, .. } = &body[call.location.block].terminator().kind else { continue };
        let Some(receiver) = args.first().and_then(|a| a.node.place()) else { continue };
        let TyKind::Closure(def, args) = *receiver.ty(body, tcx).ty.kind() else { continue };
        let Some(name) = receiver_column(tcx, body, &names, call.location, receiver, false) else { continue };
        let mut fates = Vec::new();
        for (field, outcomes) in call.capture_fates.iter().enumerate() {
            // A by-reference field's fate describes the reference, not the
            // captured lender. Only account for values actually moved in.
            let mut sources = facts.call_relationships.captures(def, field)
                .filter(|c| c.transfer == super::call_relationships::CaptureTransfer::Move)
                .filter_map(|c| c.source.as_ref());
            let Some(source) = sources.next() else { continue };
            if !sources.all(|s| s == source) { continue; }
            fates.push(CapturedFate { name: source.clone(), outcomes: outcomes.clone(),
                needs_drop: args.as_closure().upvar_tys()[field].needs_drop(tcx, body.typing_env(tcx)),
                borrowed: call.borrowed_captures.contains(&field) });
        }
        // (lfQ: the receiver is moved out of its binding before the
        // arguments are evaluated; a normal path from there that reaches the
        // function's return without the call skips it.)
        let skippable = definition(body, call.location, receiver).is_some_and(|def| {
            let (mut stack, mut seen) = (vec![def.block], BTreeSet::new());
            while let Some(b) = stack.pop() {
                if b == call.location.block || body[b].is_cleanup || !seen.insert(b) { continue; }
                if matches!(body[b].terminator().kind, TerminatorKind::Return) { return true; }
                stack.extend(crate::facts::graph::borrow_edges(body[b].terminator()));
            }
            false
        });
        if skippable { out.bypassable.insert(call.location); }
        let timing = if skippable { crate::svg_generator::data::CallTiming::AfterArguments } else { crate::svg_generator::data::CallTiming::Direct };
        out.calls.insert((name, call.row), (fates, timing));
    }
    // (lfQ: `f(return)`: MIR moves f out for the call, then leaves; the
    // call is never built. By the HIR call whose callee the move reads.)
    {
        use rustc_utils::BodyExt;
        let typeck = tcx.typeck(body.source.def_id().expect_local());
        for (block, data) in body.basic_blocks.iter_enumerated().filter(|(_, d)| !d.is_cleanup) {
            for (i, stmt) in data.statements.iter().enumerate() {
                let StatementKind::Assign(a) = &stmt.kind else { continue };
                let Rvalue::Use(Operand::Move(p)) = &a.1 else { continue };
                let at = Location { block, statement_index: i };
                let id = body.location_to_hir_id(at);
                let rustc_hir::Node::Expr(callee) = tcx.hir_node(id) else { continue };
                let rustc_hir::Node::Expr(rustc_hir::Expr { kind: rustc_hir::ExprKind::Call(c, args), .. }) = tcx.parent_hir_node(id) else { continue };
                if c.hir_id != callee.hir_id || !args.iter().any(|arg| typeck.expr_ty(arg).is_never()) { continue; }
                if let Some(name) = names.name(tcx, body, *p) { out.never_calls.insert((name, row(at))); }
            }
        }
    }
    // Associate each standard RefCell::borrow_mut result with its receiver by
    // typed MIR operands, keyed by `(destination.local, call_location)` so a
    // local overwritten by a second `borrow_mut()` keeps both guards (CR42).
    // Its drop comes from the ElaborateDrops-backed facts.
    let mut guards = BTreeMap::new();
    for (bb, data) in body.basic_blocks.iter_enumerated().filter(|(_, b)| !b.is_cleanup) {
        let TerminatorKind::Call { func, args, destination, .. } = &data.terminator().kind else { continue };
        if !is_refmut(tcx, destination.ty(body, tcx).ty) { continue; }
        let Some((def, _)) = func.const_fn_def() else { continue };
        let standard = tcx.inherent_impl_of_assoc(def).is_some_and(|id| tcx.type_of(id).instantiate_identity().skip_normalization().ty_adt_def()
            .is_some_and(|adt| tcx.is_diagnostic_item(Symbol::intern("RefCell"), adt.did())))
            && tcx.item_name(def) == Symbol::intern("borrow_mut");
        if !standard { continue; }
        let Some(arg) = args.first().and_then(|a| a.node.place()) else { continue };
        let at = body.terminator_loc(bb);
        if let Some(column) = receiver_column(tcx, body, &names, at, arg, true) {
            guards.insert((destination.local, at), column);
        }
    }
    for (bb, data) in body.basic_blocks.iter_enumerated().filter(|(_, b)| !b.is_cleanup) {
        let TerminatorKind::Call { func, args, destination, .. } = &data.terminator().kind else { continue };
        let Some((def, _)) = func.const_fn_def() else { continue };
        if tcx.trait_of_assoc(def) != tcx.lang_items().deref_mut_trait() { continue; }
        let at = body.terminator_loc(bb);
        let Some(arg) = args.first().and_then(|a| a.node.place()) else { continue };
        let Some((borrow, guard)) = super::call_wording::operand_borrow(body, at, arg) else { continue };
        if guard.as_local().is_none() { continue; }
        let Some(created) = definition(body, borrow, guard) else { continue };
        let Some(column) = guards.get(&(guard.local, created)) else { continue };
        for (wb, block) in body.basic_blocks.iter_enumerated().filter(|(_, b)| !b.is_cleanup) {
            for (i, stmt) in block.statements.iter().enumerate() {
                let StatementKind::Assign(a) = &stmt.kind else { continue };
                let at_write = Location { block: wb, statement_index: i };
                if a.0.local == destination.local && a.0.projection.first() == Some(&ProjectionElem::Deref)
                    && definition(body, at_write, *destination) == Some(at)
                { out.guards.insert((column.clone(), row(at_write), GuardEffect::Write)); }
            }
        }
    }
    for r in &facts.rows {
        for ev in &r.facts {
            if ev.drop_route == DropRoute::Unwind { continue; }
            let Fact::TempDrop { place, remainder, early_exit, .. } = &ev.fact else { continue };
            if !place.projection.is_empty() || remainder.value == TempValue::Empty { continue; }
            // A later definition could be a different guard. Require the exact
            // reaching constructor at the destructor's original MIR location.
            let Some(created) = definition(body, ev.occurrence.at, Place::from(place.local)) else { continue };
            let Some(column) = guards.get(&(place.local, created)) else { continue };
            let how = if remainder.value == TempValue::Conditional { GuardEffect::ConditionalDrop } else { GuardEffect::Drop };
            out.guards.insert((column.clone(), early_exit.unwrap_or(r.line), how));
            out.guard_drops.insert(ev.occurrence.at, (column.clone(), early_exit.unwrap_or(r.line)));
        }
    }
    out
}
