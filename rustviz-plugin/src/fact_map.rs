//! Differential test for the renderer's input, before layout or text selection.
//! RV3_FACT_MAP names a JSONL sink. Record every mismatch with original MIR
//! coordinates. Do not feed these observations back to either implementation.
use crate::facts::{BodyFacts, DropHow, Fact, LoanSource, PlaceId, SegmentPoint};
use rustc_borrowck::consumers::{BodyWithBorrowckFacts, Borrows};
use rustc_middle::{mir::*, ty::TyCtxt};
use rustc_mir_dataflow::{
    impls::{
        EverInitializedPlaces, MaybeInitializedPlaces, MaybeLiveLocals, MaybeUninitializedPlaces,
    },
    move_paths::MoveData,
    Analysis,
};
use serde_json::{json, Value};
use std::{
    collections::{BTreeMap, BTreeSet},
    io::Write,
};

#[derive(Default, serde::Serialize)]
struct Comparison {
    body: String,
    checked: BTreeMap<&'static str, usize>,
    mismatches: Vec<Value>,
}
impl Comparison {
    fn test<T: std::fmt::Debug + PartialEq>(
        &mut self,
        category: &'static str,
        site: impl std::fmt::Debug,
        actual: T,
        expected: T,
    ) {
        *self.checked.entry(category).or_default() += 1;
        if actual != expected {
            self.mismatches.push(json!({"kind":category,"site":format!("{site:?}"),"facts":format!("{actual:?}"),"rustc":format!("{expected:?}")}));
        }
    }
}

pub(crate) fn compare<'tcx>(
    tcx: TyCtxt<'tcx>,
    bwf: &BodyWithBorrowckFacts<'tcx>,
    facts: &BodyFacts,
) {
    let Some(path) = std::env::var_os("RV3_FACT_MAP") else {
        return;
    };
    let b = &bwf.body;
    let mut diff = Comparison {
        body: tcx.def_path_str(b.source.def_id()),
        ..Default::default()
    };
    graph_views(b, &mut diff);
    // A callee with no known source for its result can still have
    // an ordinary continuation in its caller. Verify the flag the
    // row planner actually uses for terminals against MIR successors.
    for call in &facts.call_relationships.calls {
        let bb = call.location.block;
        if b[bb].is_cleanup {
            continue;
        }
        let normal = b[bb].terminator().successors().any(|to| !b[to].is_cleanup);
        diff.test("normal_return", call.location, call.can_return, normal);
    }
    let md = MoveData::gather_moves(b, tcx, |_| true);
    let paths: BTreeMap<_, _> = md
        .move_paths
        .iter_enumerated()
        .map(|(i, p)| (PlaceId::new(tcx, p.place), i))
        .collect();
    let mut initialized = MaybeInitializedPlaces::new(tcx, b, &md)
        .iterate_to_fixpoint(tcx, b, None)
        .into_results_cursor(b);
    let mut absent = MaybeUninitializedPlaces::new(tcx, b, &md)
        .iterate_to_fixpoint(tcx, b, None)
        .into_results_cursor(b);
    // Replay the complete cleanup suffix from the operand-consumed
    // state of each diverging call. The block entry on its own would
    // combine distinct inputs to a shared cleanup.
    for (bb, data) in traversal::preorder(b) {
        let TerminatorKind::Call {
            target: None,
            unwind: UnwindAction::Cleanup(start),
            ..
        } = data.terminator().kind
        else {
            continue;
        };
        if data.is_cleanup {
            continue;
        }
        let at = b.terminator_loc(bb);
        initialized.seek_after_primary_effect(at);
        absent.seek_after_primary_effect(at);
        let mut yes = initialized.get().clone();
        let mut no = absent.get().clone();
        let mut next = start;
        let mut seen = BTreeSet::new();
        let mut pending = Vec::new();
        while seen.insert(next) && b[next].is_cleanup {
            let step = &b[next];
            for (j, stmt) in step.statements.iter().enumerate() {
                let loc = Location {
                    block: next,
                    statement_index: j,
                };
                initialized
                    .analysis()
                    .apply_primary_statement_effect(&mut yes, stmt, loc);
                absent
                    .analysis()
                    .apply_primary_statement_effect(&mut no, stmt, loc);
            }
            let here = b.terminator_loc(next);
            let term = step.terminator();
            if let TerminatorKind::Drop { place, .. } = term.kind {
                let local = place.local;
                if place.projection.is_empty()
                    && (b.args_iter().any(|a| a == local)
                        || b.var_debug_info.iter().any(|d| {
                            matches!(d.value,
                        VarDebugInfoContents::Place(q) if q == place)
                        }))
                    && b.local_decls[local].ty.needs_drop(tcx, b.typing_env(tcx))
                {
                    let root = PlaceId::new(tcx, place);
                    let alive = |i: rustc_mir_dataflow::move_paths::MovePathIndex| {
                        md.move_paths[i].place.local == local
                    };
                    if md.move_paths.indices().any(|i| alive(i) && yes.contains(i)) {
                        pending.push((root, !no.iter().any(alive)));
                    }
                }
            }
            initialized
                .analysis()
                .apply_primary_terminator_effect(&mut yes, term, here);
            absent
                .analysis()
                .apply_primary_terminator_effect(&mut no, term, here);
            let mut onward = term.successors();
            let Some(target) = onward.next() else { break };
            if onward.next().is_some() {
                break;
            }
            next = target;
        }
        diff.test(
            "diverging_scope",
            at,
            facts.diverging_scope.get(&at),
            Some(&pending),
        );
    }
    let mut ever = EverInitializedPlaces::new(b, &md)
        .iterate_to_fixpoint(tcx, b, None)
        .into_results_cursor(b);
    // A second compiler fixpoint with false edges removed: a real
    // move must not be inferred from a borrow-checking-only path.
    let mut normal = b.clone();
    for d in normal.basic_blocks.as_mut().iter_mut() {
        let t = d.terminator_mut();
        if let TerminatorKind::FalseEdge { real_target, .. }
        | TerminatorKind::FalseUnwind { real_target, .. } = t.kind
        {
            t.kind = TerminatorKind::Goto {
                target: real_target,
            };
        }
    }
    let reachable: BTreeSet<_> = traversal::preorder(&normal).map(|(bb, _)| bb).collect();
    let mut executable = MaybeInitializedPlaces::new(tcx, &normal, &md)
        .exclude_inactive_in_otherwise()
        .iterate_to_fixpoint(tcx, &normal, None)
        .into_results_cursor(&normal);
    let mut live = MaybeLiveLocals
        .iterate_to_fixpoint(tcx, b, None)
        .into_results_cursor(b);
    for (&point, state) in facts.segment_points.iter().chain(&facts.row_plan_points) {
        let (at, after, to) = match point {
            SegmentPoint::Before(l) => (l, false, None),
            SegmentPoint::After(l) => (l, true, None),
            SegmentPoint::Edge { from, to } => (from, true, Some(to)),
        };
        if after {
            ever.seek_after_primary_effect(at);
            if reachable.contains(&at.block) {
                executable.seek_after_primary_effect(at);
            }
            initialized.seek_after_primary_effect(at);
            absent.seek_after_primary_effect(at);
        } else {
            ever.seek_before_primary_effect(at);
            if reachable.contains(&at.block) {
                executable.seek_before_primary_effect(at);
            }
            initialized.seek_before_primary_effect(at);
            absent.seek_before_primary_effect(at);
        }
        let to = to.or_else(|| {
            if after && at == b.terminator_loc(at.block) {
                if let TerminatorKind::Call {
                    target: Some(t), ..
                } = b[at.block].terminator().kind
                {
                    return Some(t.start_location());
                }
            }
            None
        });
        if after && to.is_none() {
            live.seek_before_primary_effect(at)
        } else {
            live.seek_after_primary_effect(to.unwrap_or(at))
        }
        let returned = match &b[at.block].terminator().kind {
            TerminatorKind::Call {
                destination,
                target: Some(t),
                ..
            } if after && at == b.terminator_loc(at.block) && to.is_none_or(|l| l.block == *t) => {
                Some(PlaceId::new(tcx, *destination))
            }
            _ => None,
        };
        for (label, p) in &state.places {
            let Some(&i) = paths.get(p) else { continue };
            let Some(status) = state.state.get(label).map(|s|s.as_str()) else {
                continue;
            };
            let fresh = |q: &PlaceId| returned.as_ref().is_some_and(|r| r.contains(q));
            let present = fresh(p) || initialized.get().contains(i);
            let missing = !fresh(p) && absent.get().contains(i);
            let partial = present
                && !missing
                && absent.get().iter().any(|j| {
                    let q = PlaceId::new(tcx, md.move_paths[j].place);
                    p.contains(&q) && !fresh(&q)
                });
            let expected = if !present {
                "empty"
            } else if missing {
                "maybe"
            } else if partial {
                "partly"
            } else {
                "own"
            };
            diff.test(
                "initialization",
                (point, p),
                state.availability(label).map(|a|{
                    use crate::facts::availability::Availability::*;
                    match a{Whole=>"own",Partial=>"partly",Conditional=>"maybe",Empty=>"empty"}
                }),
                Some(expected),
            );
            // Compare the actual caption choice as well. Rustc's
            // EverInitializedPlaces is not an all-path assignment
            // guarantee. Look backwards separately for a skipped write.
            let history = match expected {
                "empty"
                    if !ever.get().iter().any(|k| {
                        let q = PlaceId::new(tcx, md.move_paths[md.inits[k].path].place);
                        q.contains(p) || p.contains(&q)
                    }) =>
                {
                    "unassigned"
                }
                "empty" if skipped(tcx, b, &md, p, at, after) => "maybe",
                "empty" => "moved",
                "maybe"
                    if reachable.contains(&at.block)
                        && !executable.get().contains(i)
                        && !skipped(tcx, &normal, &md, p, at, after) =>
                {
                    "moved"
                }
                word => word,
            };
            diff.test("line_history", (point, p), status, history);
            if p.projection.is_empty()
                && matches!(status, "own" | "partly")
                && state.reference_types.contains_key(label)
            {
                diff.test(
                    "read_liveness",
                    (point, p),
                    state.read_references.contains(label),
                    live.get().contains(p.local),
                );
            }
        }
    }
    let mut borrow = Borrows::new(tcx, b, &bwf.region_inference_context, &bwf.borrow_set)
        .iterate_to_fixpoint(tcx, b, None)
        .into_results_cursor(b);
    let traces: BTreeMap<_, _> = facts
        .loans
        .iter()
        .filter(|l| l.trace.place.is_some())
        .map(|l| (l.loan, &l.trace.live))
        .collect();
    // Check the branch edges that the row planner actually uses.
    // Discover impossible fall-through chains by reverse propagation
    // from unreachable, independently of rows::real_successor_blocks.
    let mut dead = BTreeSet::new();
    loop {
        let before = dead.len();
        for (bb, d) in b.basic_blocks.iter_enumerated() {
            if d.statements.iter().any(|s| {
                !matches!(
                    s.kind,
                    StatementKind::Nop
                        | StatementKind::FakeRead(..)
                        | StatementKind::StorageDead(..)
                        | StatementKind::StorageLive(..)
                        | StatementKind::PlaceMention(..)
                )
            }) {
                continue;
            }
            let impossible = match d.terminator().kind {
                TerminatorKind::Unreachable => true,
                TerminatorKind::Goto { target }
                | TerminatorKind::FalseEdge {
                    real_target: target,
                    ..
                } => dead.contains(&target),
                _ => false,
            };
            if impossible {
                dead.insert(bb);
            }
        }
        if dead.len() == before {
            break;
        }
    }
    for (bb, block) in b.basic_blocks.iter_enumerated() {
        if block.is_cleanup {
            continue;
        }
        let term = b.terminator_loc(bb);
        let wanted = match &block.terminator().kind {
            TerminatorKind::SwitchInt { targets, .. } => targets
                .all_targets()
                .iter()
                .copied()
                .filter(|z| !b[*z].is_cleanup && !dead.contains(z))
                .collect::<BTreeSet<_>>(),
            _ => BTreeSet::new(),
        };
        let actual = facts
            .switches
            .iter()
            .filter_map(|s| (s.edge.switch == term).then_some(s.edge.successor))
            .collect::<BTreeSet<_>>();
        if !actual.is_empty() || !wanted.is_empty() {
            diff.test("path_condition", term, actual, wanted);
        }
    }
    path_labels(tcx,b,facts,&dead,&mut diff);
    // Test restrictions attached to the actual state in addition
    // to the borrow table. Caller and untracked edges have no
    // BorrowIndex and are checked separately from this analysis.
    for (&point, state) in facts.segment_points.iter().chain(&facts.row_plan_points) {
        let (at, after, next) = match point {
            SegmentPoint::Before(l) => (l, false, None),
            SegmentPoint::After(l) => (l, true, None),
            SegmentPoint::Edge { from, to } => (from, true, Some(to)),
        };
        if after {
            borrow.seek_after_primary_effect(at)
        } else {
            borrow.seek_before_primary_effect(at)
        }
        let mut alive = borrow
            .get()
            .iter()
            .map(|k| k.index())
            .collect::<BTreeSet<_>>();
        if let Some(to) = next {
            borrow.seek_before_primary_effect(to);
            let entered = borrow
                .get()
                .iter()
                .map(|k| k.index())
                .collect::<BTreeSet<_>>();
            alive.retain(|k| entered.contains(k));
        }
        for (name, restrictions) in &state.lent {
            for r in restrictions {
                let Some(info) = facts.loans.iter().find(|l| l.loan == r.loan) else {
                    diff.test("loan_origin", (point, name, r.loan), false, true);
                    continue;
                };
                if matches!(info.source, LoanSource::Borrow | LoanSource::Temporary)
                    && info.trace.place.is_some()
                {
                    diff.test(
                        "restriction",
                        (point, name, r.loan),
                        true,
                        alive.contains(&r.loan),
                    );
                }
            }
        }
    }
    for (bb, block) in traversal::preorder(b) {
        for statement_index in 0..=block.statements.len() {
            let at = Location {
                block: bb,
                statement_index,
            };
            borrow.seek_before_primary_effect(at);
            let wanted: BTreeSet<_> = borrow
                .get()
                .iter()
                .map(|k| k.index())
                .filter(|k| traces.contains_key(k))
                .collect();
            let actual = traces
                .iter()
                .filter_map(|(&k, t)| t.contains(&at).then_some(k))
                .collect();
            diff.test("loan_liveness", at, actual, wanted);
        }
    }
    for row in &facts.rows {
        for ev in &row.facts {
            let Fact::BorrowEnd { loan, .. } = ev.fact else {
                continue;
            };
            let Some(to) = ev.occurrence.successor else {
                continue;
            };
            if !traces.contains_key(&loan) {
                continue;
            }
            let at = ev.occurrence.at;
            borrow.seek_before_primary_effect(at);
            let before = borrow.get().iter().any(|k| k.index() == loan);
            borrow.seek_after_primary_effect(at);
            let here = before || borrow.get().iter().any(|k| k.index() == loan);
            borrow.seek_before_primary_effect(to);
            let gone = !borrow.get().iter().any(|k| k.index() == loan);
            diff.test(
                "loan_end",
                (at, to, loan),
                true,
                here && gone
                    && if at == b.terminator_loc(at.block) {
                        b[at.block]
                            .terminator()
                            .successors()
                            .any(|next| next.start_location() == to)
                    } else {
                        at.successor_within_block() == to
                    },
            );
        }
    }
    if !tcx.is_coroutine(b.source.def_id())
        || !b
            .basic_blocks
            .iter()
            .any(|bb| matches!(bb.terminator().kind, TerminatorKind::Yield { .. }))
    {
        drops(tcx, b, facts, &mut diff);
    }
    let mut log = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
        .unwrap();
    writeln!(log, "{}", serde_json::to_string(&diff).unwrap()).unwrap();
}

// Label the pre-transform instructions, not their spans. A single source
// span can have many independent normal, replacement and unwind ladders.
fn drops<'tcx>(tcx: TyCtxt<'tcx>, b: &Body<'tcx>, facts: &BodyFacts, diff: &mut Comparison) {
    let mut replay = b.clone();
    let mut sites = BTreeMap::new();
    for (bb, block) in replay
        .basic_blocks
        .as_mut_preserves_cfg()
        .iter_enumerated_mut()
    {
        let term = block.terminator_mut();
        if !matches!(term.kind, TerminatorKind::Drop { .. }) {
            continue;
        }
        let parent = term.source_info.scope;
        let mut child = replay.source_scopes[parent].clone();
        child.parent_scope = Some(parent);
        term.source_info.scope = replay.source_scopes.push(child);
        sites.insert(term.source_info.scope.index(), b.terminator_loc(bb));
    }
    if sites.is_empty() {
        return;
    }
    rustc_mir_transform::run_analysis_to_runtime_passes(tcx, &mut replay);
    // Resolve the typed owner of a pointer introduced by
    // ElaborateDrops. Follow definitions backwards, requiring a
    // dominating write and exactly the type of the original slot.
    let mut defs = BTreeMap::new();
    let mut repeated = BTreeSet::new();
    for (bb, data) in traversal::preorder(&replay) {
        for s in &data.statements {
            if let StatementKind::Assign(a) = &s.kind {
                if let Some(l) = a.0.as_local() {
                    if l.index() >= b.local_decls.len() && defs.insert(l, (bb, &a.1)).is_some() {
                        repeated.insert(l);
                    }
                }
            }
        }
    }
    let resolve = |mut bb, mut q: Place<'tcx>| -> Option<PlaceId> {
        let erase = |p: Place<'tcx>| tcx.erase_and_anonymize_regions(p.ty(&replay, tcx).ty);
        let ty = erase(q);
        let mut seen = BTreeSet::new();
        while q.local.index() >= b.local_decls.len() {
            if repeated.contains(&q.local) || !seen.insert(q.local) {
                return None;
            }
            let &(src, rv) = defs.get(&q.local)?;
            if !replay.basic_blocks.dominators().dominates(src, bb) {
                return None;
            }
            let owner = match rv {
                Rvalue::Use(Operand::Copy(p)) => *p,
                Rvalue::Cast(CastKind::Transmute, Operand::Copy(p), _) => {
                    let [prefix @ .., ProjectionElem::Field(..), ProjectionElem::Field(..)] =
                        &p.projection[..]
                    else {
                        return None;
                    };
                    let owner = Place::from(p.local).project_deeper(prefix, tcx);
                    if !owner.ty(&replay, tcx).ty.is_box()
                        || !matches!(q.projection.first(), Some(ProjectionElem::Deref))
                    {
                        return None;
                    }
                    owner
                }
                _ => return None,
            };
            q = owner.project_deeper(q.projection, tcx);
            bb = src;
        }
        (erase(q) == ty).then(|| PlaceId::new(tcx, q))
    };
    let mut effects = BTreeMap::<_, Vec<_>>::new();
    for (bb, block) in traversal::preorder(&replay) {
        let t = block.terminator();
        let Some(&at) = sites.get(&t.source_info.scope.index()) else {
            continue;
        };
        if block.is_cleanup != b[at.block].is_cleanup {
            continue;
        }
        match t.kind {
            TerminatorKind::Drop { place, .. } => {
                effects
                    .entry(at)
                    .or_default()
                    .push((bb, resolve(bb, place), false))
            }
            TerminatorKind::Call { ref args, .. } => {
                let owner = args
                    .first()
                    .and_then(|arg| arg.node.place()?.as_local())
                    .and_then(|l| defs.get(&l))
                    .and_then(|&(src, rv)| match rv {
                        Rvalue::Ref(_, BorrowKind::Mut { .. }, q) => resolve(src, *q),
                        _ => None,
                    });
                effects.entry(at).or_default().push((bb, owner, true));
            }
            _ => {}
        }
    }
    for v in effects.values_mut() {
        v.sort();
    }
    // Reproduce the real path entering a shared drop. A call's
    // destination is NOT initialized on unwind, while arguments
    // have already been consumed. Never substitute the merged
    // entry to a cleanup block for a particular unwinding call.
    let mut real = b.clone();
    for block in real.basic_blocks.as_mut().iter_mut() {
        let end = block.terminator_mut();
        if let TerminatorKind::FalseEdge { real_target, .. }
        | TerminatorKind::FalseUnwind { real_target, .. } = end.kind
        {
            end.kind = TerminatorKind::Goto {
                target: real_target,
            };
        }
    }
    let md = MoveData::gather_moves(&real, tcx, |_| true);
    let paths: BTreeMap<_, _> = md
        .move_paths
        .iter_enumerated()
        .map(|(k, q)| (PlaceId::new(tcx, q.place), k))
        .collect();
    let mut init = MaybeInitializedPlaces::new(tcx, &real, &md)
        .exclude_inactive_in_otherwise()
        .skipping_unreachable_unwind()
        .iterate_to_fixpoint(tcx, &real, None)
        .into_results_cursor(&real);
    // Independent replay of ElaborateDrops. The compiler drops an
    // unwind successor when even the children have no pending value.
    let mut dead = rustc_index::bit_set::DenseBitSet::new_empty(real.basic_blocks.len());
    for (bb, block) in traversal::preorder(&real) {
        if let TerminatorKind::Drop {
            place,
            unwind: UnwindAction::Cleanup(_),
            ..
        } = block.terminator().kind
        {
            init.seek_before_primary_effect(real.terminator_loc(bb));
            // Cross-check the runtime solver's is_unwind_dead call
            // by visiting the path and every compiler-tracked child.
            if let rustc_mir_dataflow::move_paths::LookupResult::Exact(path) =
                md.rev_lookup.find(place.as_ref())
            {
                let mut occupied = false;
                rustc_mir_dataflow::on_all_children_bits(&md, path, |i| {
                    occupied |= init.get().contains(i);
                });
                if !occupied {
                    dead.insert(bb);
                }
            }
        }
    }
    let mut absent = MaybeUninitializedPlaces::new(tcx, &real, &md)
        .skipping_unreachable_unwind(dead)
        .include_inactive_in_otherwise()
        .mark_inactive_variants_as_uninit()
        .iterate_to_fixpoint(tcx, &real, None)
        .into_results_cursor(&real);
    crate::facts::drop_input(tcx, &real, &md, |at, present, missing| {
        init.seek_before_primary_effect(at);
        absent.seek_before_primary_effect(at);
        diff.test(
            "drop_initialized",
            at,
            present,
            md.move_paths
                .indices()
                .filter(|&k| init.get().contains(k))
                .collect(),
        );
        diff.test(
            "drop_uninitialized",
            at,
            missing,
            absent.get().iter().collect(),
        );
    });
    for ev in facts.rows.iter().flat_map(|row| &row.facts) {
        let Fact::Drop {
            how, at_reassign, ..
        } = ev.fact
        else {
            continue;
        };
        let at = ev.occurrence.at;
        let TerminatorKind::Drop { place, .. } = b[at.block].terminator().kind else {
            continue;
        };
        let root = PlaceId::new(tcx, place);
        let Some(p) = &ev.place else { continue };
        let ops = effects.get(&at);
        let from = ev.occurrence.exit.unwrap_or(at);
        if ev.occurrence.exit.is_some() {
            init.seek_after_primary_effect(from);
            absent.seek_after_primary_effect(from);
        } else {
            init.seek_before_primary_effect(at);
            absent.seek_before_primary_effect(at);
        }
        let occupancy = |q: &PlaceId| {
            let mut path = q.clone();
            loop {
                if let Some(&k) = paths.get(&path) {
                    return Some((init.get().contains(k), absent.get().contains(k)));
                }
                path.projection.pop()?;
            }
        };
        // At an overwrite the question is whether a payload of the
        // old value must be destroyed, even if glue for Option itself
        // is entered. Only Some can have such a payload.
        let mut gates = Vec::new();
        let lowered = ops.is_some_and(|v| {
            v.iter().any(|(bb, op, allocation)| {
                let Some(q) = op else { return p == &root };
                if !p.contains(q) && (*allocation || !q.contains(p)) {
                    return false;
                }
                let actual = if q.contains(p) { p } else { q };
                if matches!(occupancy(actual), Some((false, _))) {
                    return false;
                }
                if at_reassign
                    && place
                        .ty(b, tcx)
                        .ty
                        .ty_adt_def()
                        .is_some_and(|d| tcx.is_lang_item(d.did(), rustc_hir::LangItem::Option))
                {
                    let def = place.ty(b, tcx).ty.ty_adt_def().unwrap();
                    let tags = possible(tcx, &real, &md, from, place);
                    let empty = def.discriminants(tcx).all(|(v, tag)| {
                        !tags.contains(&tag.val) || def.variant(v).fields.is_empty()
                    });
                    gates.push(format!("replacement {place:?} {tags:?}"));
                    if empty {
                        return false;
                    }
                }
                // A switch in an opened enum's ladder can call drop(q)
                // for one variant only. The place alone has no Downcast.
                let dom = replay.basic_blocks.dominators();
                for (test, block) in traversal::preorder(&replay) {
                    let term = block.terminator();
                    if term.source_info.scope != replay[*bb].terminator().source_info.scope
                        || !dom.dominates(test, *bb)
                    {
                        continue;
                    }
                    let Some((owner, targets)) = tag_test(block) else {
                        continue;
                    };
                    let Some(id) = resolve(test, owner) else {
                        continue;
                    };
                    let Some(&path) = paths.get(&id) else {
                        continue;
                    };
                    let owner = md.move_paths[path].place;
                    let tags = possible(tcx, &real, &md, from, owner);
                    // Walk from the selected targets, staying inside this
                    // drop's ladder. A bypass would contradict dominance.
                    let mut work = tags
                        .iter()
                        .map(|&t| targets.target_for_value(t))
                        .collect::<Vec<_>>();
                    let mut seen = BTreeSet::new();
                    gates.push(format!("{owner:?} tags={tags:?} targets={work:?}"));
                    while let Some(z) = work.pop() {
                        if !seen.insert(z) {
                            continue;
                        }
                        if replay[z].terminator().source_info.scope == term.source_info.scope {
                            work.extend(replay[z].terminator().successors());
                        }
                    }
                    if !seen.contains(bb) {
                        return false;
                    }
                }
                true
            })
        });
        // Distinguish whole, conditional, and remaining-part drops.
        // A cleared bit under an inactive downcast alone doesn't
        // prove any payload moved. Search back to a real MoveOut
        // without crossing a replacement or a new storage lifetime.
        let env = rustc_middle::ty::TypingEnv::post_analysis(tcx, b.source.def_id());
        let expected = if !lowered {
            DropHow::NothingToDrop
        } else if occupancy(p) == Some((true, true)) {
            DropHow::DropsIfInit
        } else if absent.get().iter().any(|k| {
            let place = md.move_paths[k].place;
            let part = PlaceId::new(tcx, place);
            p != &part
                && p.contains(&part)
                && place.ty(&real, tcx).ty.needs_drop(tcx, env)
                && moved_part(tcx, &real, &md, &part, from, ev.occurrence.exit.is_some())
        }) {
            DropHow::DropsRest
        } else {
            DropHow::Drops
        };
        diff.test("drop_kind", (at, p, from), how, expected);
        *diff.checked.entry("drop_glue").or_default() += 1;
        if (how != DropHow::NothingToDrop) != lowered {
            diff.mismatches.push(json!({"kind":"drop_glue","site":format!("{at:?}, {p:?}, {ops:?}"),"facts":format!("{how:?}"),"rustc":lowered,
              "origin":format!("{:?}",ev.location),"occurrence":ev.occurrence,"route":format!("{:?}",ev.drop_route),
              "gates":gates,"occupancy":occupancy(p),"effects":ops.map(|ops|ops.iter().map(|(_,q,_)|q.as_ref().and_then(occupancy)).collect::<Vec<_>>()),"source":format!("{:?}", b[from.block].terminator().kind),"from":format!("{from:?}"),"root":root,"cleanup":b[at.block].is_cleanup,"term":format!("{:?}",b[at.block].terminator().kind)}));
        }
    }
}

fn tag_test<'b, 'tcx>(block: &'b BasicBlockData<'tcx>) -> Option<(Place<'tcx>, &'b SwitchTargets)> {
    let TerminatorKind::SwitchInt {
        ref discr,
        ref targets,
    } = block.terminator().kind
    else {
        return None;
    };
    let key = discr.place()?;
    let stmt = block.statements.iter().rev().find_map(|s| match &s.kind {
        StatementKind::Assign(a) if a.0 == key => Some(&a.1),
        _ => None,
    })?;
    if let Rvalue::Discriminant(p) = stmt {
        Some((*p, targets))
    } else {
        None
    }
}

// Independent forward reachability of a discriminant value. Cross
// products are intentional: predecessor sets alone lose the tag carried
// through a join. No claim about a tag across an aliasing mutation.
fn possible<'tcx>(
    tcx: TyCtxt<'tcx>,
    body: &Body<'tcx>,
    md: &MoveData<'tcx>,
    at: Location,
    q: Place<'tcx>,
) -> BTreeSet<u128> {
    let Some(def) = q.ty(body, tcx).ty.ty_adt_def() else {
        return BTreeSet::new();
    };
    let all = def
        .discriminants(tcx)
        .map(|(_, d)| d.val)
        .collect::<BTreeSet<_>>();
    let covers = |p: Place<'tcx>| p.local == q.local && q.projection.starts_with(p.projection);
    if body.basic_blocks.iter().flat_map(|b|&b.statements).any(|s|matches!(&s.kind,
        StatementKind::Assign(a) if matches!(a.1,Rvalue::RawPtr(_,p)|Rvalue::Ref(_,BorrowKind::Mut{..},p) if covers(p)))){return all}
    let mut reachable = BTreeSet::new();
    let mut visited = BTreeSet::new();
    let mut work = vec![(START_BLOCK, all.clone())];
    while let Some((bb, mut tags)) = work.pop() {
        if !visited.insert((bb, tags.clone())) {
            continue;
        }
        let block = &body[bb];
        for (i, stmt) in block.statements.iter().enumerate() {
            let loc = Location {
                block: bb,
                statement_index: i,
            };
            if loc == at {
                reachable.extend(&tags)
            }
            if md.loc_map[loc]
                .iter()
                .any(|&m| covers(md.move_paths[md.moves[m].path].place))
            {
                tags.clear()
            }
            match &stmt.kind {
                StatementKind::Assign(a) if covers(a.0) => {
                    tags = match &a.1 {
                        Rvalue::Aggregate(kind, _) if a.0 == q => match **kind {
                            AggregateKind::Adt(_, v, ..) => {
                                BTreeSet::from([def.discriminant_for_variant(tcx, v).val])
                            }
                            _ => all.clone(),
                        },
                        Rvalue::Use(op) if a.0 == q && op.place().is_some() => {
                            let src = op.place().unwrap();
                            // Staged replacement: the old Drop separates the
                            // constructor from the move into its destination.
                            let mut defs =
                                body.basic_blocks.iter_enumerated().flat_map(|(b, d)| {
                                    d.statements.iter().enumerate().filter_map(move |(j, s)| {
                                        match &s.kind {
                                            StatementKind::Assign(a) if a.0 == src => {
                                                Some((b, j, s))
                                            }
                                            _ => None,
                                        }
                                    })
                                });
                            let unique = defs.next().filter(|(b, j, _)| {
                                defs.next().is_none()
                                    && (if *b == bb {
                                        *j < i
                                    } else {
                                        body.basic_blocks.dominators().dominates(*b, bb)
                                    })
                            });
                            unique
                                .and_then(|(_, _, s)| match &s.kind {
                                    StatementKind::Assign(a) if a.0 == src => Some(match &a.1 {
                                        Rvalue::Aggregate(k, _) => match **k {
                                            AggregateKind::Adt(_, v, ..) => BTreeSet::from([def
                                                .discriminant_for_variant(tcx, v)
                                                .val]),
                                            _ => all.clone(),
                                        },
                                        _ => all.clone(),
                                    }),
                                    _ => None,
                                })
                                .unwrap_or_else(|| all.clone())
                        }
                        _ => all.clone(),
                    }
                }
                StatementKind::SetDiscriminant {
                    place,
                    variant_index,
                } if **place == q => {
                    tags = BTreeSet::from([def.discriminant_for_variant(tcx, *variant_index).val]);
                }
                _ => {}
            }
        }
        let loc = body.terminator_loc(bb);
        if loc == at {
            reachable.extend(&tags)
        }
        if md.loc_map[loc]
            .iter()
            .any(|&m| covers(md.move_paths[md.moves[m].path].place))
        {
            tags.clear()
        }
        for next in block.terminator().successors() {
            let mut edge = tags.clone();
            if let Some((_, t)) = tag_test(block).filter(|(p, _)| *p == q) {
                edge.retain(|v| t.target_for_value(*v) == next);
                if edge.is_empty() && !tags.is_empty() {
                    continue;
                }
            }
            if matches!(block.terminator().kind, TerminatorKind::Call{destination,target,..} if
                target==Some(next) && covers(destination))
            {
                edge = all.clone()
            }
            work.push((next, edge));
        }
    }
    reachable
}

// Is there any path from this storage lifetime's start without an
// assignment to this place or an enclosing aggregate? Search a cut,
// not the row, stopping each predecessor independently at its first
// reaching definition. No facts::body transfer functions are used.
fn skipped<'tcx>(
    tcx: TyCtxt<'tcx>,
    b: &Body<'tcx>,
    md: &MoveData<'tcx>,
    p: &PlaceId,
    at: Location,
    after: bool,
) -> bool {
    let mut pending = vec![(at.block, at.statement_index + usize::from(after))];
    let mut seen = BTreeSet::new();
    'scan: while let Some((bb, end)) = pending.pop() {
        if !seen.insert((bb, end)) {
            continue;
        }
        for j in (0..end).rev() {
            let l = Location {
                block: bb,
                statement_index: j,
            };
            if md.init_loc_map[l]
                .iter()
                .any(|k| PlaceId::new(tcx, md.move_paths[md.inits[*k].path].place).contains(p))
            {
                continue 'scan;
            }
            if let Some(s) = b[bb].statements.get(j) {
                match s.kind {
                    StatementKind::StorageLive(x) if x == p.local => return true,
                    StatementKind::StorageDead(x) if x == p.local => continue 'scan,
                    _ => (),
                }
            }
        }
        if bb == START_BLOCK && p.local.index() > b.arg_count {
            return true;
        }
        for &from in &b.basic_blocks.predecessors()[bb] {
            if !b[from].is_cleanup {
                pending.push((from, b[from].statements.len() + 1))
            }
        }
    }
    false
}

fn moved_part<'tcx>(
    tcx: TyCtxt<'tcx>,
    b: &Body<'tcx>,
    md: &MoveData<'tcx>,
    part: &PlaceId,
    at: Location,
    after: bool,
) -> bool {
    let mut todo = vec![(at.block, at.statement_index + usize::from(after))];
    let mut visited = BTreeSet::new();
    'block: while let Some((bb, cut)) = todo.pop() {
        if !visited.insert((bb, cut)) {
            continue;
        }
        for j in (0..cut).rev() {
            if let Some(s) = b[bb].statements.get(j) {
                if matches!(s.kind,StatementKind::StorageLive(x)|StatementKind::StorageDead(x) if x==part.local)
                {
                    continue 'block;
                }
            }
            let at = Location {
                block: bb,
                statement_index: j,
            };
            if md.init_loc_map[at]
                .iter()
                .any(|k| PlaceId::new(tcx, md.move_paths[md.inits[*k].path].place).contains(part))
            {
                continue 'block;
            }
            if md.loc_map[at]
                .iter()
                .any(|k| PlaceId::new(tcx, md.move_paths[md.moves[*k].path].place).contains(part))
            {
                return true;
            }
        }
        for &pred in &b.basic_blocks.predecessors()[bb] {
            todo.push((pred, b[pred].statements.len() + 1))
        }
    }
    false
}


// Establish which written arms a successor can first execute. Trace
// through the lowered pattern tests, guards, and desugared continuations
// until we find a span in a body. A binding, guard or discriminant test
// is not evidence that the corresponding body was selected.
fn path_labels<'tcx>(
    tcx:TyCtxt<'tcx>,b:&Body<'tcx>,facts:&BodyFacts,dead:&BTreeSet<BasicBlock>,diff:&mut Comparison
){
    use rustc_hir::{ExprKind,Node,BinOpKind};
    use rustc_utils::BodyExt;
    for edge in &facts.switches {
        let (Some(branch),Some(claim))=(edge.branch,edge.arm) else{continue};
        let at=edge.edge.switch;
        let target=edge.edge.successor;
        let TerminatorKind::SwitchInt{discr,targets}=&b[at.block].terminator().kind else{continue};
        let source=b.source_info(at).span;
        let node=tcx.hir_node(branch);
        let (arms,boolean)=match node{
            Node::Expr(e)=>match e.kind{
                ExprKind::If(cond,yes,no)=>{
                    let mut arms=vec![(0,yes.span)];
                    if let Some(no)=no{arms.push((1,no.span));}
                    (arms,(source==cond.span && !matches!(cond.kind,ExprKind::Let(..))).then_some(true))
                }
                ExprKind::Match(_,arms,_)=> (arms.iter().enumerate().map(|(i,arm)|(i,arm.body.span)).collect(),None),
                ExprKind::Binary(op,_,right) if matches!(op.node,BinOpKind::And|BinOpKind::Or)=>
                    (vec![(0,right.span)],Some(op.node==BinOpKind::And)),
                ExprKind::Loop(block,_,rustc_hir::LoopSource::While,_)=>match block.expr.map(|expr|expr.kind){
                    Some(ExprKind::If(cond,yes,Some(_)))=>
                        (vec![(0,yes.span)],(source==cond.span && !matches!(cond.kind,ExprKind::Let(..))).then_some(true)),
                    _=>(vec![],None),
                },
                _=>(vec![],None),
            },
            Node::LetStmt(s)=>(s.els.map(|e|vec![(0,e.span)]).unwrap_or_default(),None),
            _=>(vec![],None),
        };
        let mut possible=BTreeSet::new();
        if let Some(pass)=boolean.filter(|_|discr.ty(&b.local_decls,tcx).is_bool()){
            for truth in [false,true]{
                if targets.target_for_value(u128::from(truth))==target{
                    possible.insert(usize::from(truth!=pass));
                }
            }
        }
        // Desugarings have overlapping written spans. Resolve the
        // branches via the enum discriminator and rustc's HIR variant
        // DefId. Never infer the variant from its ordinal.
        if let Node::Expr(rustc_hir::Expr{kind:ExprKind::Match(_,items,
            rustc_hir::MatchSource::TryDesugar(..)|rustc_hir::MatchSource::ForLoopDesugar),..})=node {
            if let Some(variant)=selected_variant(tcx,b,at,target) {
                for (i,a) in items.iter().enumerate(){
                    let rustc_hir::PatKind::Struct(rustc_hir::QPath::Resolved(_,path),..)=a.pat.kind else{continue};
                    if path.res.opt_def_id()==Some(variant) {possible.insert(i);}
                }
            }
            let site=(at,target,branch);
            if possible.is_empty(){diff.test("arm_unresolved",site,Some(claim),None)}
            else{diff.test("arm_variant",site,BTreeSet::from([claim]),possible)}
            continue
        }
        if let Node::LetStmt(s)=node{
            use rustc_hir::{PatKind,QPath,def::DefKind};
            if let (PatKind::TupleStruct(QPath::Resolved(_,path),parts,_),Some(tag))=
                (&s.pat.kind,selected_variant(tcx,b,at,target)){
                let want=match path.res {
                    rustc_hir::def::Res::Def(DefKind::Ctor(..),ctor)=>Some(tcx.parent(ctor)),
                    rustc_hir::def::Res::Def(DefKind::Variant,id)=>Some(id),
                    _=>None,
                };
                if let Some(needed)=want{
                    if needed!=tag{possible.insert(0);}
                    else if parts.iter().all(|p|matches!(p.kind,PatKind::Wild|PatKind::Binding(_,_,_,None))){
                        possible.insert(1);
                    }
                }
            }
        }
        let mut queue=vec![target];
        let mut checked=BTreeSet::new();
        'walk: while let Some(bb)=queue.pop(){
            if bb==at.block || b[bb].is_cleanup || dead.contains(&bb) || !checked.insert(bb){continue}
            let d=&b[bb];
            if let Node::Expr(rustc_hir::Expr{kind:ExprKind::Loop(block,_,rustc_hir::LoopSource::While,_),..})=node{
                // The synthetic break has the *whole loop's* span.
                // Identify it by the destination of the HIR break.
                if let Some(ExprKind::If(_,_,Some(no)))=block.expr.map(|e|e.kind){
                    if (0..=d.statements.len()).any(|statement_index|{
                        let id=b.location_to_hir_id(Location{block:bb,statement_index});
                        id==no.hir_id || tcx.hir_parent_iter(id).any(|(id,_)|id==no.hir_id)
                    }){
                        possible.insert(1);continue
                    }
                }
            }
            if let TerminatorKind::FalseEdge {real_target,imaginary_target}=d.terminator().kind {
                let pat=d.terminator().source_info.span;
                // The false edge for a final successful pattern goes
                // to the continuation. Its imaginary edge alone enters
                // the failed-pattern path. Require a distinct candidate
                // and exclude guarded arms.
                if real_target!=imaginary_target{
                    if let Node::LetStmt(s)=node{
                        if s.pat.span==pat && s.els.is_some(){
                            possible.insert(1); continue
                        }
                    }
                    if let Node::Expr(rustc_hir::Expr{kind:ExprKind::Match(_,items,_),..})=node {
                        let indices=items.iter().enumerate().filter(|(_,a)|a.pat.span==pat).collect::<Vec<_>>();
                        if let [(i,a)]=indices.as_slice() {
                          if a.guard.is_none() &&
                            matches!(a.body.kind, ExprKind::Break(..)|ExprKind::Continue(..)|ExprKind::Ret(..)){
                            possible.insert(*i);continue
                          }
                        }
                    }
                }
            }
            if let Node::LetStmt(s)=node{
                if d.statements.iter().any(|stmt|{
                    let StatementKind::Assign(a)=&stmt.kind else{return false};
                    let LocalInfo::User(BindingForm::Var(v))=b.local_decls[a.0.local].local_info() else{return false};
                    a.0.projection.is_empty() && s.pat.span.contains(v.pat_span)
                }){
                    possible.insert(1);
                    continue
                }
            }
            // A destructor on a failed let-chain often points to
            // the then-block's closing brace. It is *not* execution
            // of that block. Restrict span evidence to computations.
            let evaluate=matches!(d.terminator().kind,TerminatorKind::Call{..}|TerminatorKind::SwitchInt{..}|TerminatorKind::Assert{..});
            for info in d.statements.iter().filter_map(|stmt|{
                matches!(stmt.kind,StatementKind::Assign(..)).then_some(stmt.source_info)
            }).chain(evaluate.then_some(d.terminator().source_info)){
                let raw=info.span;
                if raw.is_dummy(){continue}
                if let Node::Expr(e)=node {
                    if matches!(e.kind,ExprKind::If(_,_,None)) && raw==e.span.shrink_to_hi(){
                        possible.insert(1);continue 'walk;
                    }
                }
                if raw.is_empty(){continue}
                // Preserve the expansion nesting. Two bodies may
                // have the same outer call site, e.g. matches! or a
                // user macro invoking a second macro in each arm.
                let mut cursor=Some(raw);
                while let Some(span)=cursor {
                    let inside:Vec<_>=arms.iter().filter(|(_,s)|
                        s.ctxt()==span.ctxt() && !span.is_dummy() && !span.is_empty() && s.contains(span)
                    ).collect();
                    if let [&(arm,_)]=inside.as_slice(){possible.insert(arm);continue 'walk}
                    cursor=span.parent_callsite().filter(|s|*s!=span);
                }
            }
            match d.terminator().kind{
                TerminatorKind::FalseEdge{real_target,..}|TerminatorKind::FalseUnwind{real_target,..}=>queue.push(real_target),
                _=>queue.extend(d.terminator().successors()),
            }
        }
        let shape=match node{
            Node::Expr(e)=>match e.kind{
                ExprKind::If(..)=>"if",ExprKind::Match(..)=>"match",ExprKind::Loop(..)=>"loop",
                ExprKind::Binary(..)=>"binary",_=>"expr"
            },
            Node::LetStmt(_)=>"let",
            _=>"other"
        };
        let point=(at,target,branch,shape,source,arms);
        if possible.is_empty(){
            diff.test("arm_unresolved",point,Some(claim),None);
        }else{
            diff.test("arm_commit",point,BTreeSet::from([claim]),possible);
        }
    }
}


fn selected_variant<'tcx>(tcx:TyCtxt<'tcx>,b:&Body<'tcx>,at:Location,next:BasicBlock)->Option<rustc_hir::def_id::DefId>{
    let block=&b[at.block];
    let TerminatorKind::SwitchInt{discr,targets}=&block.terminator().kind else{return None};
    let tested=discr.place()?;
    let source=block.statements.iter().rev().find_map(|s|{
        let StatementKind::Assign(a)=&s.kind else{return None};
        (a.0==tested).then_some(&a.1)
    })?;
    let Rvalue::Discriminant(q)=source else{return None};
    let rustc_middle::ty::Adt(adt,_)=*q.ty(b,tcx).ty.kind() else{return None};
    if !adt.is_enum(){return None}
    let mut tags=adt.discriminants(tcx).filter(|(_,d)|targets.target_for_value(d.val)==next);
    let (tag,_)=tags.next()?;
    if tags.next().is_some(){return None}
    Some(adt.variant(tag).def_id)
}

// Migration guard. Replay each old reader's edge policy against the
// original compiler terminator, before applying higher-level pruning.
// The ordered lists matter for switches with several equal targets.
fn graph_views(b:&Body<'_>,diff:&mut Comparison) {
    use crate::facts::graph::{self,View};
    let mut reverse = vec![Vec::new(); b.basic_blocks.len()];
    for (from, data) in b.basic_blocks.iter_enumerated() {
        for to in data.terminator().successors() {
            reverse[to.index()].push(from);
        }
    }
    for (bb, data) in b.basic_blocks.iter_enumerated() {
        let t=data.terminator();
        let full=t.successors().collect::<Vec<_>>();
        let real=match t.kind{
            TerminatorKind::FalseEdge{real_target,..}|TerminatorKind::FalseUnwind{real_target,..}=>vec![real_target],
            _=>full.clone(),
        };
        let normal=|v:&Vec<BasicBlock>|v.iter().copied().filter(|&z|!b[z].is_cleanup).collect::<Vec<_>>();
        let rn=normal(&real);
        let cn=normal(&full);
        let display=rn.iter().copied().filter(|&z|{
            let mut here=z;
            for _ in 0..=8{
                let d=&b[here];
                if d.statements.iter().any(|s|!matches!(s.kind,
                    StatementKind::StorageLive(_)|StatementKind::StorageDead(_)|StatementKind::Nop|
                    StatementKind::FakeRead(..)|StatementKind::PlaceMention(..))){return true}
                match d.terminator().kind{
                    TerminatorKind::Goto{target}|TerminatorKind::FalseEdge{real_target:target,..}=>here=target,
                    TerminatorKind::Unreachable=>return false,
                    _=>return true,
                }
            }
            true
        }).collect::<Vec<_>>();
        diff.test("graph_borrow_check",bb,View::BorrowCheck.successors(b,bb),full);
        diff.test("graph_setup_runs",bb,View::RuntimeWithUnwind.successors(b,bb),real);
        diff.test("graph_inputs",bb,graph::incoming(b,bb),reverse[bb.index()].as_slice());
        diff.test("graph_checked_normal",bb,View::CheckedNormal.successors(b,bb),cn);
        diff.test("graph_runtime_normal",bb,View::RuntimeNormal.successors(b,bb),rn);
        diff.test("graph_rows",bb,graph::executable(b,bb),display);
    }
}
