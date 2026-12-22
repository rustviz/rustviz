//! Staged construction of `BodyModel` from MIR, borrowck facts, and the state table.
//!
//! `build` runs each stage in order over typed intermediate structs (`BuildPrep`,
//! `LetBindingsAndJumps`, `CallAndMacroScan`, `BuildCtx`, `BuildState`, `RouteSetup`,
//! `RegionGeometry`, `ExitPlan`, `BuiltPlaces`, `FinalizedArrows`) so each pass has
//! explicit inputs and outputs.

use super::*;

/// Entry point for `BodyModel::build`: executes all construction stages in sequence
/// and returns the completed `BodyModel`.
#[allow(clippy::too_many_arguments)]
pub(super) fn build<'tcx>(
    tcx: TyCtxt<'tcx>,
    body: &Body<'tcx>,
    bwf: &BodyWithBorrowckFacts<'tcx>,
    facts: &BodyFacts,
    table: &StateTable,
    function: FunctionStart,
    shared: &[(String, Vec<PlaceId>)],
    binding_cache: &crate::expr_visitor_utils::BindingNameCache,
) -> BodyModel {
    let mut prep = prepare_samples_and_transfers(tcx, body, facts);
    let let_and_jumps = collect_let_bindings_and_jumps(
        tcx,
        body,
        facts,
        &prep.samples,
        &mut prep.transfers,
    );
    let scan = scan_calls_macros_and_statics(
        tcx,
        body,
        facts,
        function,
        &prep.samples,
        &prep.flow,
    );
    let transfers = std::mem::take(&mut prep.transfers);
    let mut bctx = BuildCtx {
        tcx,
        body,
        bwf,
        facts,
        table,
        function,
        shared,
        binding_cache,
        prep,
        let_and_jumps,
        scan,
    };
    let mut st = BuildState::new(tcx, body, bwf, transfers);

    collect_row_facts(&bctx, &mut st);
    let (element_sources, created_temps) = collect_element_temp_and_write_effects(&bctx, &mut st);
    scan_mir_transfers_and_calls(&bctx, &mut st);
    let (result_slots, conditional_stores) = collect_call_result_loan_transfers(&bctx, &mut st);
    collect_orphan_loan_transfers(&bctx, &mut st, &result_slots, &conditional_stores);

    let mut route_setup = collect_params_and_continuations(&bctx, &mut st);
    collect_leaving_arms_and_targets(&bctx, &mut route_setup);
    let (mut routes, loop_heads) = populate_route_exits_and_loops(&bctx, &route_setup);
    populate_route_cond_falls_and_departures(&bctx, &st, &route_setup, &mut routes);

    let mut geom = collect_rpo_merges_dead_and_regions(&bctx, &route_setup, &mut routes);
    compute_exit_paths_and_branch_rows(&mut bctx, &route_setup, &mut routes, &mut geom);
    let exit_plan = resolve_exit_points_and_end_bypasses(&bctx, &mut st, &route_setup, &mut routes, &geom);

    let mut built_places = build_place_models(&bctx, &st, &route_setup, &routes, &geom, &exit_plan);
    resolve_place_contents(&bctx, &mut built_places);
    build_temporary_models(&bctx, &st, &route_setup, &routes, &geom, &created_temps, &mut built_places);

    let finalized = finalize_arrows_and_records(&bctx, &mut st, &route_setup, &routes, &geom, &built_places);
    attach_ends_and_boundary_effects(&bctx, &mut st, &route_setup, &routes, &geom, &mut built_places, &element_sources, &finalized.release_notes);
    collect_source_stores_and_assemble_model(
        bctx,
        st,
        route_setup,
        routes,
        loop_heads,
        geom,
        exit_plan,
        built_places,
        finalized,
    )
}

/// Stage 1 output: reachable samples, transfer collections,
/// and arm end rows derived from `Body` and `BodyFacts`.
struct BuildPrep<'a, 'tcx> {
    body_exec: exec::ExecOrder,
    decided: Vec<rustc_hir::HirId>,
    samples: Vec<Sample>,
    continuing: BTreeMap<(usize, Occurrence), edge_truth::Continuation>,
    return_paths: Vec<edge_truth::ReturnPath>,
    terminals: Vec<(usize, Vec<SourceArm>, SegmentPoint)>,
    flow: ModelFlow<'a, 'tcx>,
    transfers: Vec<transfers::Transfer>,
    constructions: Vec<transfers::Construction>,
    transfer_exemptions: Vec<(Occurrence, &'static str)>,
    arm_ends: Vec<(SourceArm, usize)>,
}

/// Stage 2 output: `let`-binding existence/staging ranges and arm `break`/`continue` jump metadata.
struct LetBindingsAndJumps {
    let_bindings: LetBindings,
    arm_jumps: Vec<(SourceArm, usize)>,
    jump_targets: Vec<(SourceArm, rustc_span::Span)>,
}

/// Stage 3 output: body-wide call, macro, static, and sample-lookup indexes.
struct CallAndMacroScan<'tcx> {
    spelling: crate::facts::borrow_spelling::BorrowSpelling<'tcx>,
    runs: BTreeSet<rustc_middle::mir::BasicBlock>,
    rpo_order: BTreeMap<rustc_middle::mir::BasicBlock, usize>,
    typing_env: rustc_middle::ty::TypingEnv<'tcx>,
    return_is_unit: bool,
    return_is_copy: bool,
    body_name: String,
    body_id: BodyId,
    calls: BTreeMap<Location, CallInfo>,
    rc_calls: BTreeMap<Location, crate::svg_generator::data::RcCall>,
    written_calls: BTreeMap<Location, String>,
    chained_methods: BTreeSet<Location>,
    result_types: BTreeMap<Location, String>,
    macro_site_at: BTreeMap<Location, Location>,
    statics: BTreeMap<Local, rustc_hir::def_id::DefId>,
    synthetic_locals: BTreeSet<Local>,
    sample_of: BTreeMap<SegmentPoint, Vec<usize>>,
}

/// Read-only shared context passed through every post-scan stage of `BodyModel::build`.
struct BuildCtx<'a, 'tcx> {
    tcx: TyCtxt<'tcx>,
    body: &'a Body<'tcx>,
    bwf: &'a BodyWithBorrowckFacts<'tcx>,
    facts: &'a BodyFacts,
    table: &'a StateTable,
    function: FunctionStart,
    shared: &'a [(String, Vec<PlaceId>)],
    binding_cache: &'a crate::expr_visitor_utils::BindingNameCache,
    prep: BuildPrep<'a, 'tcx>,
    let_and_jumps: LetBindingsAndJumps,
    scan: CallAndMacroScan<'tcx>,
}

/// Mutable accumulators populated across effect-collection, MIR-transfer, loan, and finalization stages.
struct BuildState<'a, 'tcx> {
    transfers: Vec<transfers::Transfer>,
    by_sample: BTreeMap<usize, Vec<(String, EffectKind, Option<Local>)>>,
    stored_through: BTreeMap<usize, ReferenceTarget>,
    tied_only: BTreeSet<(usize, PlaceId)>,
    inherited_ends: BTreeSet<(usize, String)>,
    reinit_fields: BTreeSet<(usize, String)>,
    param_exits: BTreeMap<(Local, usize), Vec<rustc_middle::mir::Location>>,
    extra: BTreeMap<String, Vec<(usize, EffectKind, &'static str, Option<EffectIx>)>>,
    coverage: Coverage,
    reborrow_kills: BTreeSet<EffectId>,
    arrows: Vec<Arrow>,
    arrow_records: Vec<ArrowRecord>,
    borrow_consumers: BTreeMap<rustc_middle::mir::Location, Option<crate::facts::call_relationships::CallId>>,
    release_samples: BTreeMap<usize, usize>,
    end_occurrences: Vec<EndOccurrence>,
    end_liveness: crate::facts::liveness::Liveness<'a, 'tcx>,
    record_locs: Vec<Option<rustc_middle::mir::Location>>,
    ctx: AttachCtx,
    effects: Vec<ModelEffect>,
    drop_records: Vec<DropRecord>,
    writes: Vec<ModelWrite>,
    owner_writes: Vec<OwnerWrite>,
    payload_borrows: Vec<PayloadBorrow>,
}

impl<'a, 'tcx> BuildState<'a, 'tcx> {
    fn new(
        tcx: TyCtxt<'tcx>,
        body: &'a Body<'tcx>,
        bwf: &'a BodyWithBorrowckFacts<'tcx>,
        transfers: Vec<transfers::Transfer>,
    ) -> Self {
        Self {
            transfers,
            by_sample: BTreeMap::new(),
            stored_through: BTreeMap::new(),
            tied_only: BTreeSet::new(),
            inherited_ends: BTreeSet::new(),
            reinit_fields: BTreeSet::new(),
            param_exits: BTreeMap::new(),
            extra: BTreeMap::new(),
            coverage: Coverage::default(),
            reborrow_kills: BTreeSet::new(),
            arrows: Vec::new(),
            arrow_records: Vec::new(),
            borrow_consumers: BTreeMap::new(),
            release_samples: BTreeMap::new(),
            end_occurrences: Vec::new(),
            end_liveness: crate::facts::liveness::Liveness::new(tcx, body, bwf),
            record_locs: Vec::new(),
            ctx: AttachCtx::default(),
            effects: Vec::new(),
            drop_records: Vec::new(),
            writes: Vec::new(),
            owner_writes: Vec::new(),
            payload_borrows: Vec::new(),
        }
    }
}

/// Shared helper methods on `BuildCtx` (formerly inline closures in `BodyModel::build`).
impl<'a, 'tcx> BuildCtx<'a, 'tcx> {
    fn cleanup_rows(&self, at: rustc_middle::mir::Location) -> Vec<usize> {
        let mut rows: Vec<usize> = self.facts.legs.cleanup.get(&at).into_iter().flatten().map(|c| c.row).collect();
        rows.sort_unstable();
        rows.dedup();
        rows
    }

    fn rpo_of(&self, block: rustc_middle::mir::BasicBlock) -> usize {
        self.scan.rpo_order.get(&block).copied().unwrap_or(usize::MAX)
    }

    fn call_endpoint(&self, at: Location) -> Endpoint {
        if let Some(&canonical) = self.scan.macro_site_at.get(&at) {
            return Endpoint::CallSite(canonical);
        }
        self.scan.calls.get(&at)
            .and_then(|c| c.callee.map(|callee| Endpoint::Call(crate::facts::call_relationships::CallId { callee, at })))
            .unwrap_or(Endpoint::CallSite(at))
    }

    fn callee_at(&self, at: rustc_middle::mir::Location) -> Option<String> {
        let data = self.body.basic_blocks.get(at.block)?;
        if at.statement_index != data.statements.len() { return None; }
        match &data.terminator().kind {
            TerminatorKind::Call { func, fn_span, .. } => callee_name(self.tcx, func, *fn_span),
            _ => None,
        }
    }

    fn source_place(&self, place: Place<'tcx>, at: Location) -> PlaceId {
        PlaceId::new(self.tcx, referent_place(self.tcx, self.body, &self.prep.flow, place, at).unwrap_or(place))
    }

    fn line_of(&self, span: rustc_span::Span) -> usize {
        self.tcx.row_of(span.source_callsite()).0
    }

    fn label_of(&self, location: rustc_middle::mir::Location) -> (String, Vec<String>) {
        let hir = self.body.location_to_hir_id(location);
        (hir_label(hir), crate::facts::syntax_notes::effect_ancestors(self.tcx, hir).into_iter().map(hir_label).collect::<Vec<_>>())
    }

    fn record(
        &self,
        arrow: &Arrow,
        at: Option<rustc_middle::mir::Location>,
        edge: Option<MirEdge>,
        transfer: Option<&'static str>,
    ) -> ArrowRecord {
        let tcx = self.tcx;
        let body = self.body;
        let facts = self.facts;
        let flow = &self.prep.flow;
        let typing_env = self.scan.typing_env;
        let body_id = &self.scan.body_id;
        let bctx = self;
        let moved = at.and_then(|at| transfer_at(body, at));
        let resolved = moved.and_then(|(p, _)| resolved_place_label(tcx, body, facts, p));
        let kind = match arrow {
            Arrow::Release { .. } => "release",
            Arrow::Return { .. } => transfer.or(moved.map(|(_, k)| k)).unwrap_or("return"),
            _ => transfer.or(moved.map(|(_, k)| k)).unwrap_or(match arrow {
                Arrow::Move { .. } => "move", Arrow::Copy { .. } => "copy",
                Arrow::Borrow { kind, .. } => kind, _ => "move",
            }),
        };
        let copy_value = moved.map(|(p, _)| {
            let ty = tcx.erase_and_anonymize_regions(p.ty(body, tcx).ty);
            tcx.type_is_copy_modulo_regions(typing_env, ty)
        });
        let loan = match arrow {
            Arrow::Release { loan, .. } => Some(*loan),
            _ => None,
        };
        let mut converted = Vec::new();
        ArrowRecord {
            consumer_id: None,
            destination_place: at.and_then(|at| assigned_place(body, at)).map(|p| PlaceId::new(tcx, p)),
            to_places: at.and_then(|at| assigned_place(body, at)).and_then(|p| facts.column(&PlaceId::new(tcx, p))).map(|c| c.place.clone()).into_iter().collect(),
            from_places: moved.map_or_else(Vec::new, |(p, _)| source_column_places(tcx, facts, p)),
            arrow: arrow.clone(), ends: Vec::new(), body: body_id.clone(), at,
            place: moved.map(|(p, _)| format!("{p:?}")),
            source_place: moved.zip(at).map(|((p, _), at)| bctx.source_place(p, at)),
            coercion_input: false, copied_reference: None, macro_alias: None, receiver_call_row: None, receiver_call_at: None, place_label: resolved.as_ref().map(|(l, _)| l.clone()),
            place_words: moved.and_then(|(p, _)| record_place_phrase(tcx, body, facts, p)),
            // A call may have several operands. Its individual argument
            // records below supply the operand; the first argument alone
            // cannot identify a fact's payload.
            payload_label: moved.filter(|_| at.is_some_and(|at| at.statement_index < body[at.block].statements.len()))
                .and_then(|(p, _)| payload_phrase(tcx, body, facts, p)),
            result_store: None, destination_stores: Vec::new(), source_stores: Vec::new(),
            destination_label: at.and_then(|at| aggregate_destination_phrase(tcx, body, facts, &flow, at, &mut converted)),
            destination_converted: !converted.is_empty(), conversions: converted,
            projected: resolved.is_some_and(|(_, proj)| proj),
            from_columns: moved.map_or_else(Vec::new, |(p, _)| source_columns(tcx, facts, p)),
            transfer: kind, edge, call: at.and_then(|at| bctx.callee_at(at)), from_call: None, consumer: None, from_protocol: None,
            call_result: None, provenance_known: true, takes_option: false, unwrap_reference: false, tied_lenders: Vec::new(),
            protocol: at.and_then(|at| occurrence_protocol(tcx, body, at).or_else(|| desugared_statement(tcx, body, &flow, at))), via: None, stored_shared: None, stored_keeps: None, stored_by: None, destination_temp: None, loan, copy_value,
            value_type: moved.map(|(p, _)| crate::facts::semantics::ValueType::of(tcx, typing_env, p.ty(body, tcx).ty)),
            value_noun: moved.and_then(|(p, _)| aggregate_noun_phrase(tcx, p.ty(body, tcx).ty)), staged_branch_result: false, preparing: false, staged_binding: None,
            release_leg: None, release_condition: None, release_holder_proven: false, release_remaining: Vec::new(),
            effect: None, condition: None, wrapped_in: None, alternative: None,
            operand_of: Vec::new(), destination_part: None, callable: None, callable_place: None, callable_local: None, inline_closure: false, capture_call: None,
        }
    }
}

/// Resolves the outermost macro expansion metadata for a span, if the span came from a macro.
fn outer_macro_data(
    _tcx: TyCtxt<'_>,
    span: rustc_span::Span,
) -> Option<(rustc_span::hygiene::ExpnId, String, Option<rustc_hir::def_id::DefId>)> {
    if !span.from_expansion() { return None; }
    let mut expn = span.ctxt().outer_expn();
    let mut data = expn.expn_data();
    if matches!(data.kind, rustc_span::hygiene::ExpnKind::Desugaring(rustc_span::hygiene::DesugaringKind::ForLoop)) {
        return None;
    }
    while data.call_site.from_expansion() {
        let next_expn = data.call_site.ctxt().outer_expn();
        let outer = next_expn.expn_data();
        if !matches!(outer.kind, rustc_span::hygiene::ExpnKind::Macro(rustc_span::hygiene::MacroKind::Bang, _)) { break; }
        expn = next_expn;
        data = outer;
    }
    if let rustc_span::hygiene::ExpnKind::Macro(rustc_span::hygiene::MacroKind::Bang, name) = data.kind {
        Some((expn, format!("{name}!"), data.macro_def_id))
    } else { None }
}

/// Stage 1: filters `facts.legs.samples` and terminals to reachable blocks outside
/// never-returning calls, identifies never-initialized bindings, initializes `ModelFlow`,
/// collects value transfers/constructions/exemptions, and records arm end rows.
fn prepare_samples_and_transfers<'a, 'tcx>(
    tcx: TyCtxt<'tcx>,
    body: &'a Body<'tcx>,
    facts: &'a BodyFacts,
) -> BuildPrep<'a, 'tcx> {
    // The samples the model reads, with the branches MIR decides.
    // (a) Only samples in blocks the start reaches: an unreachable
    // arm's code (`_ => {} 1 => { … }`) never runs and borrowck has no
    // state there, so it observes nothing (no hole, no cell).
    // (b) A leg names only arms of branches with two arms or more: a
    // one-arm `match` (the `match into_iter(..) { mut iter => … }` a
    // `for` loop lowers to) decides nothing, so it is no branch and its
    // arm is no leg (the leg labels then agree with the branch keys,
    // `BodyModel::branches`). (An irrefutable `if let` keeps its
    // checked-only `else`: borrowck checks that path.)
    let body_exec = exec::ExecOrder::build_from_body(body);
    let reachable: BTreeSet<_> = reachable_blocks(body).into_iter().collect();
    let one_arm = |b: rustc_hir::HirId| matches!(tcx.hir_node(b), rustc_hir::Node::Expr(rustc_hir::Expr { kind: rustc_hir::ExprKind::Match(_, [_], _), .. }));
    let decided: Vec<rustc_hir::HirId> = facts.switches.iter().filter_map(|s| s.branch)
        .chain(facts.legs.samples.iter().flat_map(|s| s.leg.iter().map(|a| a.branch)))
        .fold(Vec::new(), |mut acc, b| {
            if !acc.contains(&b) && !one_arm(b) { acc.push(b); }
            acc
        });
    let mut samples: Vec<Sample> = facts.legs.samples.iter()
        .filter(|s| point_locations(s.input).iter().chain(point_locations(s.output).iter()).all(|l| reachable.contains(&l.block)))
        .map(|s| decided_sample(s, &decided)).collect();
    // An arm that ends in a call leaves by the call's own return edge. The
    // call's effect is observed on its row (`Row`, up to `After(call)`);
    // the edge starts there, not before the call ran once more.
    if crate::text_oracle::v2::enabled() {
        let done: BTreeSet<rustc_middle::mir::Location> = samples.iter().filter(|s| s.effect && matches!(s.boundary, LegBoundary::Row(_)))
            .filter_map(|s| match (s.input, s.output) {
                (SegmentPoint::Before(a), SegmentPoint::After(b)) if a == b && a == body.terminator_loc(a.block)
                    && matches!(body[a.block].terminator().kind, TerminatorKind::Call { .. }) => Some(a),
                _ => None,
            }).collect();
        for s in samples.iter_mut().filter(|s| matches!(s.boundary, LegBoundary::ArmExit(_))) {
            if let (SegmentPoint::Before(a), SegmentPoint::Edge { from, .. }) = (s.input, s.output) {
                if a == from && done.contains(&a) { s.input = SegmentPoint::After(a); }
            }
        }
    }
    let continuing = edge_truth::continuations(body, facts);
    let return_paths = edge_truth::returns(tcx, body, facts);
    let terminals: Vec<(usize, Vec<SourceArm>, SegmentPoint)> = facts.legs.terminals.iter()
        .map(|(row, leg, point)| (*row, leg.iter().copied().filter(|a| decided.contains(&a.branch)).collect(), *point)).collect();
    // Fact effects, with the samples they occupy.
    // (Each effect's place name, kind, and MIR local when the fact names it.)
    // M0: the one value-flow service every tracer below asks.
    let flow = ModelFlow::new(tcx, body, facts);
    // (Loans whose reference is stored through another reference, and
    // where: `stored_through_reference`.)
    let transfers = transfers::collect(tcx, body, facts, &flow);
    let constructions = transfers::constructions(tcx, body, facts, &flow);
    let transfer_exemptions = facts.rows.iter().flat_map(|r| &r.facts).filter_map(|ev| {
        if !matches!(ev.fact, Fact::Copy { .. }) { return None; }
        let at = ev.occurrence.at;
        let data = &body[at.block];
        let reason = match data.statements.get(at.statement_index).map(|s| &s.kind) {
            Some(StatementKind::Assign(a)) => match &a.1 {
                Rvalue::BinaryOp(..) | Rvalue::UnaryOp(..) => "operator",
                Rvalue::Discriminant(..) => "condition",
                _ => return None,
            },
            None => match data.terminator().kind {
                TerminatorKind::Call { call_source: rustc_middle::mir::CallSource::OverloadedOperator, .. } => "operator",
                TerminatorKind::Call { call_source: rustc_middle::mir::CallSource::MatchCmp, .. }
                    | TerminatorKind::SwitchInt { .. } => "condition",
                _ => return None,
            },
            _ => return None,
        };
        Some((ev.occurrence, reason))
    }).collect();
    // Each drawn arm's executable edge into its conditional's join, with
    // the init state of every column on it (`Join::incoming`).
    let mut arm_ends: Vec<(SourceArm, usize)> = Vec::new();
    for sample in &samples {
        for arm in &sample.leg {
            if arm_ends.iter().any(|(a, _)| a == arm) { continue; }
            if let Some(end) = arm_end_row(tcx, *arm) { arm_ends.push((*arm, end)); }
        }
    }
    BuildPrep {
        body_exec,
        decided,
        samples,
        continuing,
        return_paths,
        terminals,
        flow,
        transfers,
        constructions,
        transfer_exemptions,
        arm_ends,
    }
}

/// Stage 2: computes `LetBindings` existence ranges and staging metadata (for plain
/// and destructuring `let` statements), marks staged transfers, and collects arm
/// `break`/`continue` jump rows and targets from `body`, `facts`, and `samples`.
fn collect_let_bindings_and_jumps<'tcx>(
    tcx: TyCtxt<'tcx>,
    body: &Body<'tcx>,
    facts: &BodyFacts,
    samples: &[Sample],
    transfers: &mut [transfers::Transfer],
) -> LetBindingsAndJumps {
    // Where each `let` binding with an initializer exists, and where it
    // comes into existence (`LetBindings`).
    let mut let_bindings = LetBindings::default();
    // (From a read of the binding at `(block, from)` on, the reachable
    // statement ranges until its storage ends.)
    let existence = |local: Local, block: rustc_middle::mir::BasicBlock, statement_index: usize, ranges: &mut Vec<(rustc_middle::mir::BasicBlock, usize, usize)>| {
        let mut work = vec![(block, statement_index)];
        while let Some((bb, from)) = work.pop() {
            if ranges.iter().any(|&(b, first, _)| b == bb && first <= from) { continue; }
            let statements = &body.basic_blocks[bb].statements;
            let end = (from..statements.len()).find(|&i| matches!(statements[i].kind, StatementKind::StorageDead(l) if l == local));
            ranges.push((bb, from, end.unwrap_or(statements.len())));
            if end.is_none() { work.extend(crate::facts::graph::borrow_edges(body.basic_blocks[bb].terminator()).map(|to| (to, 0))); }
        }
    };
    use rustc_hir::{ExprKind, MatchSource};
    let init_kind = |init: &rustc_hir::Expr<'_>| match init.kind {
        ExprKind::If(..) | ExprKind::Match(_, _, MatchSource::Normal) => LetInit::Branch,
        ExprKind::Block(..) => LetInit::Block,
        ExprKind::Loop(_, _, rustc_hir::LoopSource::Loop, _) => LetInit::Loop,
        _ => LetInit::Expr,
    };
    // (The MIR of the initializer expression itself, its span's.)
    let whole_of = |span: rustc_span::Span| -> BTreeSet<rustc_middle::mir::Location> {
        body.basic_blocks.iter_enumerated().flat_map(|(block, data)| (0..=data.statements.len())
            .map(move |statement_index| rustc_middle::mir::Location { block, statement_index }))
            .filter(|&l| body.source_info(l).span.source_callsite().with_parent(None) == span.with_parent(None)).collect()
    };
    let inner_of = |init: &rustc_hir::Expr<'_>| -> BTreeSet<BranchId> {
        facts.switches.iter().filter_map(|switch| switch.branch.filter(|b| *b != init.hir_id))
            .filter(|&branch| tcx.hir_parent_iter(branch).any(|(id, _)| id == init.hir_id)).map(branch_key).collect()
    };
    for (block, data) in body.basic_blocks.iter_enumerated() {
        for (statement_index, statement) in data.statements.iter().enumerate() {
            let StatementKind::FakeRead(read) = &statement.kind else { continue };
            let (rustc_middle::mir::FakeReadCause::ForLet(_), place) = &**read else { continue };
            let Some(local) = place.as_local() else { continue };
            existence(local, block, statement_index, let_bindings.reads.entry(local).or_default());
            // (The read's binding: the declaration of exactly this local,
            // a `let` of a plain binding pattern with an initializer.)
            let at = rustc_middle::mir::Location { block, statement_index };
            let Some(binding) = body.local_decls[local].source_info.scope.lint_root(&body.source_scopes) else { continue };
            if facts.bindings.declarations.get(&binding) != Some(&local) { continue; }
            let Some((_, rustc_hir::Node::LetStmt(stmt))) = tcx.hir_parent_iter(binding).next() else { continue };
            let (Some(init), None) = (stmt.init, stmt.els) else { continue };
            let span = init.span.source_callsite();
            let row = tcx.end_row_of(span).0;
            let done = let_bindings.completions.entry(local).or_insert_with(|| BindingCompletion { reads: Vec::new(), row, init: init_kind(init),
                pattern: None, whole: whole_of(span), inner: BTreeSet::new() });
            done.reads.push(at);
            done.inner.extend(inner_of(init));
        }
    }
    // A destructuring `let` (`let (a, b) = if …`, a struct, slice or
    // nested pattern): MIR stores the initializer's value into a
    // temporary, then each binding's own store takes its part (the
    // pattern's MIR, whose spans are the pattern's). A binding exists
    // from its store on; a store into the temporary before then
    // stages the pattern's value.
    let mut destructured: BTreeMap<rustc_hir::ItemLocalId, (&rustc_hir::LetStmt<'_>, Vec<(Local, String)>)> = BTreeMap::new();
    for (&local, name) in &facts.bindings.locals {
        let Some(binding) = body.local_decls[local].source_info.scope.lint_root(&body.source_scopes) else { continue };
        if facts.bindings.declarations.get(&binding) != Some(&local) { continue; }
        let Some((_, rustc_hir::Node::LetStmt(stmt))) = tcx.hir_parent_iter(binding)
            .find(|(_, node)| !matches!(node, rustc_hir::Node::Pat(_) | rustc_hir::Node::PatField(_))) else { continue };
        if stmt.init.is_none() || stmt.els.is_some() || matches!(stmt.pat.kind, rustc_hir::PatKind::Binding(.., None)) { continue; }
        destructured.entry(stmt.hir_id.local_id).or_insert_with(|| (stmt, Vec::new())).1.push((local, name.clone()));
    }
    for (_, (stmt, mut bindings)) in destructured {
        let Some(init) = stmt.init else { continue };
        let pat = stmt.pat.span.source_callsite();
        // (In pattern order.)
        let mut order = Vec::new();
        stmt.pat.each_binding(|_, id, _, _| order.push(id));
        bindings.sort_by_key(|(local, _)| order.iter().position(|id| facts.bindings.declarations.get(id) == Some(local)));
        let span = init.span.source_callsite();
        let row = tcx.end_row_of(span).0;
        let pattern = LetPattern(let_bindings.patterns.len());
        let whole = whole_of(span);
        let inner = inner_of(init);
        let mut stored = false;
        for &(local, _) in &bindings {
            let stores: Vec<(rustc_middle::mir::Location, Option<Local>)> = body.basic_blocks.iter_enumerated().filter(|(_, d)| !d.is_cleanup)
                .flat_map(|(block, data)| data.statements.iter().enumerate().filter_map(move |(statement_index, st)| {
                    let StatementKind::Assign(a) = &st.kind else { return None };
                    if a.0.as_local() != Some(local) || !pat.contains(st.source_info.span.source_callsite()) { return None; }
                    let from = match &a.1 { Rvalue::Use(op) => op.place(), Rvalue::Ref(_, _, p) => Some(*p), _ => None };
                    Some((rustc_middle::mir::Location { block, statement_index },
                        from.map(|p| p.local).filter(|l| !facts.bindings.locals.contains_key(l))))
                })).collect();
            if stores.is_empty() { continue; }
            stored = true;
            let ranges = let_bindings.reads.entry(local).or_default();
            for &(at, _) in &stores { existence(local, at.block, at.statement_index, ranges); }
            for &(_, slot) in &stores { if let Some(slot) = slot { let_bindings.slots.entry(slot).or_insert(local); } }
            let_bindings.completions.insert(local, BindingCompletion { reads: stores.iter().map(|(at, _)| *at).collect(), row,
                init: init_kind(init), pattern: Some(pattern), whole: whole.clone(), inner: inner.clone() });
        }
        if !stored { continue; }
        let_bindings.patterns.push(bindings.into_iter().map(|(_, name)| name).collect());
        for (block, data) in body.basic_blocks.iter_enumerated() {
            for statement_index in 0..=data.statements.len() {
                let at = rustc_middle::mir::Location { block, statement_index };
                if pat.contains(body.source_info(at).span.source_callsite()) { let_bindings.pattern_rows.insert(at, row); }
            }
        }
    }
    // S2: a transport stored into a `let` binding's slot before the
    // binding exists stages the initializer's value (tr1's `staged`):
    // the binding gets it only where its `let` finishes. (A receipt's
    // local is its store's; an operand's store is `proof.store`, at
    // the transport itself when not staged already. A borrowed
    // temporary's contents, mf2's "holds", name the referent, which
    // exists already: nothing of it is staged.)
    for transfer in transfers.iter_mut().filter(|t| !t.staged && t.how != "holds") {
        let store = if transfer.source_side { transfer.proof.store.as_ref().filter(|p| p.projection.is_empty()).map(|p| p.local) }
            else { Some(transfer.local) };
        if store.is_some_and(|local| let_bindings.staged(local, transfer.at, transfer.row).is_some()) { transfer.staged = true; }
    }
    // Each arm that leaves through the `break` or `continue` it ends with.
    let mut arm_jumps: Vec<(SourceArm, usize)> = Vec::new();
    let mut jump_targets: Vec<(SourceArm, rustc_span::Span)> = Vec::new();
    for sample in samples {
        for arm in &sample.leg {
            if arm_jumps.iter().any(|(a, _)| a == arm) { continue; }
            if let Some((row, target)) = arm_jump_row(tcx, *arm) {
                arm_jumps.push((*arm, row));
                jump_targets.push((*arm, target));
            }
        }
    }
    LetBindingsAndJumps {
        let_bindings,
        arm_jumps,
        jump_targets,
    }
}

/// Stage 3: scans MIR blocks and `facts.rows` to collect running blocks, RPO order,
/// return type properties, call metadata (`calls`, `rc_calls`, `written_calls`,
/// `chained_methods`, `result_types`), macro expansion sites, static bindings,
/// synthetic locals, and the `sample_of` lookup map.
fn scan_calls_macros_and_statics<'a, 'tcx>(
    tcx: TyCtxt<'tcx>,
    body: &'a Body<'tcx>,
    facts: &'a BodyFacts,
    function: FunctionStart,
    samples: &[Sample],
    flow: &ModelFlow<'a, 'tcx>,
) -> CallAndMacroScan<'tcx> {
    let spelling = crate::facts::borrow_spelling::BorrowSpelling::collect(tcx, function.body.expect_local());
    let runs = running_blocks(tcx, body);
    let rpo_order: BTreeMap<rustc_middle::mir::BasicBlock, usize> = body.basic_blocks.reverse_postorder().iter()
        .enumerate().map(|(i, b)| (*b, i)).collect();
    let typing_env = body.typing_env(tcx);
    let ret_ty = tcx.erase_and_anonymize_regions(body.return_ty());
    let return_is_unit = ret_ty.is_unit();
    let return_is_copy = tcx.type_is_copy_modulo_regions(typing_env, ret_ty);
    let body_name = tcx.def_path_str(function.body);
    let body_id = BodyId::new(function.body, body_name.clone());
    let mut calls: BTreeMap<Location, CallInfo> = BTreeMap::new();
    let mut rc_calls = BTreeMap::new();
    let mut written_calls = BTreeMap::new();
    let mut chained_methods = BTreeSet::new();
    let mut result_types = BTreeMap::new();
    let mut macro_sites: std::collections::HashMap<rustc_span::hygiene::ExpnId, Location> = std::collections::HashMap::new();
    let mut macro_site_at: BTreeMap<Location, Location> = BTreeMap::new();
    for (block, data) in body.basic_blocks.iter_enumerated() {
        if let TerminatorKind::Call { func, args, fn_span, destination, .. } = &data.terminator().kind {
            let at = body.terminator_loc(block);
            if let Some(name) = written_callee_at(tcx, body, at, &facts.bindings.locals) {
                if chained_method_at(tcx, body, at) { chained_methods.insert(at); }
                written_calls.insert(at, name);
            }
            if let Some(name) = result_type_name(tcx, destination.ty(body, tcx).ty) {
                result_types.insert(at, name);
            }
            if let Some(rc) = func.const_fn_def().and_then(|(def, args)| crate::expr_visitor_utils::rc_call_of_def(&tcx, def, args)) {
                rc_calls.insert(at, rc);
            }
            let callee = func.const_fn_def().map(|(def, _)| def);
            let macro_info = outer_macro_data(tcx, *fn_span);
            let indirect_name = || -> Option<String> {
                if let Some(operand) = func.place() {
                    if let Some(traced) = flow.value(operand, at) {
                        if let crate::facts::flow::Origin::Place(place) = traced.origin {
                            if let Some((name, _)) = resolved_place_label(tcx, body, facts, place) {
                                return Some(name);
                            }
                        }
                    }
                }
                let sm = tcx.sess.source_map();
                let hid = body.location_to_hir_id(at);
                if let rustc_hir::Node::Expr(e) = tcx.hir_node(hid) {
                    if !e.span.from_expansion() {
                        match &e.kind {
                            rustc_hir::ExprKind::MethodCall(seg, ..) => return Some(seg.ident.to_string()),
                            rustc_hir::ExprKind::Call(callee, _) => {
                                if let Ok(t) = sm.span_to_snippet(callee.span) {
                                    let mut s = t.trim();
                                    if !matches!(callee.kind, rustc_hir::ExprKind::Closure(_)) {
                                        while let Some(inner) = s.strip_prefix('(').and_then(|x| x.strip_suffix(')')) {
                                            s = inner.trim();
                                        }
                                    }
                                    return Some(without_generic_args(s));
                                }
                            }
                            _ => {}
                        }
                    }
                }
                sm.span_to_snippet(*fn_span).ok().map(|t| {
                    let head = t.split('(').next().unwrap_or("").trim();
                    let head = head.rsplit('.').next().unwrap_or(head).trim();
                    without_generic_args(head)
                }).filter(|s| !s.is_empty())
            };
            let protocol = occurrence_protocol(tcx, body, at);
            let callable_col = (protocol == Some("closure-call")).then(|| callable_column(tcx, body, facts, &flow, at)).flatten();
            let callable_place = callable_col.as_ref().filter(|(_, _, exact)| *exact).map(|(_, p, _)| p.clone());
            let raw_name = if protocol == Some("for-loop") {
                callee.map(|def| tcx.item_name(def).to_string()).or_else(|| callee_name(tcx, func, *fn_span))
            } else if protocol == Some("closure-call") {
                callable_col.as_ref().filter(|(_, _, exact)| *exact).map(|(n, _, _)| n.clone())
                    .or_else(indirect_name)
                    .or_else(|| callee_name(tcx, func, *fn_span))
            } else {
                callee_name(tcx, func, *fn_span).or_else(indirect_name)
            };
            if let Some(raw_name) = raw_name {
                let is_macro = macro_info.is_some() && raw_name.ends_with('!');
                let macro_def = if is_macro { macro_info.as_ref().and_then(|(_, _, d)| *d) } else { None };
                let kind = crate::facts::semantics::CallKind::of(tcx, func);
                let empty_closure_args = protocol == Some("closure-call") && args.get(1).is_some_and(|a| {
                    matches!(a.node.ty(body, tcx).kind(), rustc_middle::ty::TyKind::Tuple(ts) if ts.is_empty())
                });
                // Index/IndexMut and compound-assignment calls (`+=`, etc.) are named by
                // their construct (`the indexing v[0]`, `The compound assignment total += x`)
                // via `operator_phrase`, not as a bare operator symbol.
                let is_compound_assign = callee.is_some_and(|def| tcx.item_name(def).as_str().ends_with("_assign"));
                let name = if protocol == Some("index") || is_compound_assign {
                    callee.map_or(raw_name, |def| tcx.item_name(def).to_string())
                } else {
                    raw_name
                };
                let operator = !is_macro && !is_compound_assign && !matches!(protocol, Some("index" | "closure-call")) && callee.is_some_and(|def| {
                    let item = tcx.item_name(def);
                    operator_symbol(item.as_str()).is_some_and(|sym| sym == name)
                });
                if let Some((expn, _, _)) = macro_info.as_ref().filter(|_| is_macro) {
                    let canonical = *macro_sites.entry(*expn).or_insert(at);
                    macro_site_at.insert(at, canonical);
                    calls.entry(canonical).or_insert(CallInfo {
                        callee: None, name: name.clone(), kind: crate::facts::semantics::CallKind::Unknown,
                        protocol: None, operator: false, is_macro: true, macro_def, empty_closure_args: false, callable_place: None,
                    });
                    if at != canonical {
                        calls.insert(at, CallInfo {
                            callee, name, kind, protocol, operator, is_macro, macro_def, empty_closure_args, callable_place,
                        });
                    }
                } else {
                    calls.insert(at, CallInfo {
                        callee, name, kind, protocol, operator, is_macro, macro_def, empty_closure_args, callable_place,
                    });
                }
            }
        }
    }
    // Record macro borrow statements (`FactDest::Macro(loc)`) under the same
    // canonical invocation `Location` so they coalesce with macro calls.
    let macro_data_at = |loc: Location| {
        if let Some(d) = outer_macro_data(tcx, body.source_info(loc).span) {
            return Some(d);
        }
        let hir_id = body.location_to_hir_id(loc);
        let nodes = std::iter::once(tcx.hir_node(hir_id)).chain(tcx.hir_parent_iter(hir_id).map(|(_, n)| n));
        for n in nodes.take(12) {
            let sp = match n {
                rustc_hir::Node::Expr(e) => e.span,
                rustc_hir::Node::Stmt(st) => st.span,
                rustc_hir::Node::Block(b) => b.span,
                rustc_hir::Node::LetStmt(ls) => ls.span,
                _ => return None,
            };
            if let Some(d) = outer_macro_data(tcx, sp) {
                return Some(d);
            }
        }
        None
    };
    for row in &facts.rows {
        for ev in &row.facts {
            if let Some(crate::facts::schema::FactDest::Macro(loc)) = ev.dest {
                if let Some((expn, name, macro_def)) = macro_data_at(loc) {
                    let canonical = *macro_sites.entry(expn).or_insert(loc);
                    macro_site_at.insert(loc, canonical);
                    calls.entry(canonical).or_insert(CallInfo {
                        callee: None, name, kind: crate::facts::semantics::CallKind::Unknown,
                        protocol: None, operator: false, is_macro: true, macro_def, empty_closure_args: false, callable_place: None,
                    });
                }
            }
        }
    }
    // Statics: a temporary holding a static's address names the static
    // (`GREETING`, `opaque_reborrow::EMPTY`) wherever it is used.
    let mut statics: BTreeMap<Local, rustc_hir::def_id::DefId> = BTreeMap::new();
    for data in body.basic_blocks.iter() {
        for stmt in &data.statements {
            let StatementKind::Assign(assign) = &stmt.kind else { continue };
            if let Rvalue::Use(rustc_middle::mir::Operand::Constant(c)) = &assign.1 {
                if let Some(def) = c.check_static_ptr(tcx) {
                    statics.insert(assign.0.local, def);
                }
            }
        }
    }
    // Temporaries the facts track (`BodyFacts::temps`, which includes
    // every `TempDrop` place): the walk may draw them as synthetic
    // columns.
    let synthetic_locals: BTreeSet<Local> = facts.rows.iter().flat_map(|row| &row.facts)
        .filter_map(|ev| match &ev.fact { Fact::TempDrop { place, .. } => Some(place.local), _ => None })
        .chain(facts.temps.iter().map(|t| t.local)).collect();
    let mut sample_of: BTreeMap<SegmentPoint, Vec<usize>> = BTreeMap::new();
    for (index, sample) in samples.iter().enumerate() {
        sample_of.entry(sample.output).or_default().push(index);
    }
    // (RV3_SITE_CENSUS: every fact effect, with its source row, so the
    // census can tell an effect no mark binds from a clause with no
    // MIR effect.)
    CallAndMacroScan {
        spelling,
        runs,
        rpo_order,
        typing_env,
        return_is_unit,
        return_is_copy,
        body_name,
        body_id,
        calls,
        rc_calls,
        written_calls,
        chained_methods,
        result_types,
        macro_site_at,
        statics,
        synthetic_locals,
        sample_of,
    }
}

/// Intermediate output of `process_row_fact_samples` passed to `emit_row_fact_arrows`
/// for a single row fact that matched at least one `LegMap` sample.
struct MatchedRowFact<'a> {
    found: &'a [usize],
    id: usize,
    row: usize,
    end: Option<usize>,
}

/// Stage 4: iterates every row fact in `facts.rows`, attaching samples, drops,
/// extra/inherited/reinit effects, and end occurrences, then emitting borrow,
/// release, move, and copy arrows.
fn collect_row_facts<'a, 'tcx>(bctx: &BuildCtx<'a, 'tcx>, st: &mut BuildState<'a, 'tcx>) {
    let census = debug().site_census;
    for row in &bctx.facts.rows {
        for ev in &row.facts {
            if let Some(matched) = process_row_fact_samples(bctx, st, census, row, ev) {
                emit_row_fact_arrows(bctx, st, ev, matched);
            }
        }
    }
}

/// Stage 4a: records coverage, drop records, sample attachments, field-end inheritance,
/// and release-end resolution for a single `RowFact`, returning sample match details if drawn.
fn process_row_fact_samples<'b, 'a, 'tcx>(
    bctx: &'b BuildCtx<'a, 'tcx>,
    st: &mut BuildState<'a, 'tcx>,
    census: bool,
    row: &crate::facts::schema::Row,
    ev: &crate::facts::schema::Ev,
) -> Option<MatchedRowFact<'b>> {
    let tcx = bctx.tcx;
    let body = bctx.body;
    let bwf = bctx.bwf;
    let facts = bctx.facts;
    let table = bctx.table;
    let function = bctx.function;
    let samples = &bctx.prep.samples[..];
    let body_exec = &bctx.prep.body_exec;
    let continuing = &bctx.prep.continuing;
    let flow = &bctx.prep.flow;
    let runs = &bctx.scan.runs;
    let body_name = &bctx.scan.body_name;
    let body_id = &bctx.scan.body_id;
    let sample_of = &bctx.scan.sample_of;
    let by_sample = &mut st.by_sample;
    let inherited_ends = &mut st.inherited_ends;
    let reinit_fields = &mut st.reinit_fields;
    let extra = &mut st.extra;
    let coverage = &mut st.coverage;
    let reborrow_kills = &mut st.reborrow_kills;
    let end_occurrences = &mut st.end_occurrences;
    let mut end_liveness = &mut st.end_liveness;
    let ctx = &mut st.ctx;
    let mut effects = &mut st.effects;
    let drop_records = &mut st.drop_records;
    let caller_end = matches!(ev.fact, Fact::BorrowEnd { loan, .. } | Fact::HoldEnd { loan, .. }
        if facts.loans.iter().any(|l| l.loan == loan && l.source == LoanSource::Caller));
    let continued = match ev.fact {
        Fact::BorrowEnd { loan, .. } => continuing.get(&(loan, ev.occurrence)),
        _ => None,
    };
    let kind = if caller_end { EffectKind::HoldEnd } else { EffectKind::of(&ev.fact) };
    let fact_effect = EffectId { body: body_id.clone(), occurrence: ev.occurrence,
        slot: effect_slot(tcx, body, facts, ev, &body_id), role: kind };
    if census {
        eprintln!("RV3_EFFECT\t{body_name}\t{}\t{}\t{:?}", row.line, sites::effect_token(&fact_effect), ev.drop_route);
    }
    if let Some(drop) = drop_record(tcx, body, facts, &flow, row.line, ev, fact_effect.clone()) {
        drop_records.push(drop);
    }
    coverage.effects += 1;
    let places = effect_places(tcx, body, bwf, facts, ev);
    if ev.drop_route == DropRoute::Unwind {
        coverage.not_drawn += 1;
        // (M0: an unwind route's effect keeps its identity; it is never drawn.)
        ctx.ids.push((fact_effect,
            EdgeKind::Cleanup, ev.order));
        return None;
    }
    // (lfM, R2: the end of a reborrow through a reference, the
    // `&mut *r` that `vec![r]` makes, where r's storage ends,
    // while every holder of the reborrow still holds the loan r
    // held (`v`, assigned the branch's vector, keeps `&mut a`):
    // nothing the student can use is released there, and the
    // holder doesn't stop using anything. The base loan's own
    // end, at the holder's last use, states the release.)
    if let Fact::BorrowEnd { loan, .. } = &ev.fact {
        if reborrow_kill(tcx, body, bwf, facts, ev, *loan, &body_exec, &mut end_liveness) {
            coverage.not_drawn += 1;
            reborrow_kills.insert(fact_effect.clone());
            ctx.ids.push((fact_effect, EdgeKind::CheckedOnly, ev.order));
            return None;
        }
    }
    let loan = match ev.fact {
        Fact::Borrow { loan, .. } | Fact::BorrowEnd { loan, .. } | Fact::HoldEnd { loan, .. } => Some(loan),
        _ => None,
    };
    let index = ctx.records.len();
    ctx.records.push(EffectRec { kind, places: places.clone(), loan });
    let id = ctx.ids.len();
    let edge = if runs.contains(&ev.occurrence.at.block) { EdgeKind::Runtime } else { EdgeKind::CheckedOnly };
    ctx.ids.push((fact_effect,
        edge, ev.order));
    for at in [Some(ev.occurrence.at), ev.occurrence.successor, ev.occurrence.exit].into_iter().flatten() {
        ctx.by_location.entry(at).or_default().push(index);
    }
    let point = effect_point(ev.occurrence);
    let found = sample_of.get(&point)
        .or_else(|| sample_of.get(&SegmentPoint::After(ev.occurrence.at)))
        .or_else(|| sample_of.get(&SegmentPoint::Before(ev.occurrence.at)));
    let cleanup = if found.is_none() { bctx.cleanup_rows(ev.occurrence.at) } else { Vec::new() };
    let reason = match (places.is_empty(), found) {
        (true, _) => Some("no displayed compiler place"),
        (_, None) if cleanup.is_empty() => Some("no MIR sample at the occurrence"),
        _ => None,
    };
    if let Some(reason) = reason {
        coverage.unplaced.push(Unplaced { kind, row: row.line, place: raw_names(ev), reason });
        return None;
    }
    let (hir, ancestors) = bctx.label_of(ev.display_location);
    let sample_row = |s: &Sample| match s.boundary {
        LegBoundary::ArmEntry(arm) => arm_entry_row(tcx, arm).filter(|r| *r <= s.row).unwrap_or(s.row),
        _ => s.row,
    };
    let drawn_row = found.map_or_else(|| cleanup.first().copied().unwrap_or(row.line), |found| sample_row(&samples[found[0]]));
    for (place, role) in roles(facts, ev) {
        push_effect(&mut effects, ModelEffect { place, kind: role, row: drawn_row, hir: hir.clone(), ancestors: ancestors.clone() });
    }
    let Some(found) = found else {
        coverage.placed += 1;
        // An unsampled destructor keeps its exact occurrence in
        // DropFacts. The named-drop pass states it at that exit;
        // a row-only cleanup effect invents an unconditional drop.
        // (So does a temporary's run on one exit's edge into a
        // drop block several exits share: its exit states it.)
        if matches!(ev.fact, Fact::Drop { .. }) || matches!(ev.fact, Fact::TempDrop { .. }) && ev.occurrence.exit.is_some() { return None; }
        // (t5b, K30: so does a loan's end at a destructor that
        // only exits run, in a drop block several exits share,
        // `if c { return } else { return }` with a holder that
        // needs drop: each exit's drop of the holder is stated
        // at that exit, the end with it. A row-only end there
        // is a stray "a borrow ends" mark below code that
        // never gets there.)
        let exits_only = |at: rustc_middle::mir::Location| {
            let drops: Vec<&Ev> = facts.rows.iter().flat_map(|r| &r.facts)
                .filter(|e| matches!(e.fact, Fact::Drop { .. }) && e.occurrence.at == at && e.drop_route != DropRoute::Unwind).collect();
            !drops.is_empty() && drops.iter().all(|e| e.occurrence.exit.is_some())
        };
        if matches!(ev.fact, Fact::BorrowEnd { .. } | Fact::HoldEnd { .. }) && ev.occurrence.exit.is_none() && exits_only(ev.occurrence.at) { return None; }
        for place in &places {
            extra.entry(place.clone()).or_default().extend(cleanup.iter().map(|&r| (r, kind, "cleanup", Some(EffectIx(id as u32)))));
        }
        return None;
    };
    coverage.placed += 1;
    // The local of the fact's own path, for the place that is that
    // path's column (same-name bindings are different places).
    let path_column = match &ev.fact {
        Fact::Init { .. } | Fact::Move { .. } | Fact::Copy { .. }
        | Fact::Drop { .. } | Fact::ScopeEnd { .. } => ev.place.as_ref().and_then(|p| facts.drawn_column(p)).map(|c| c.name.clone())
            .or_else(|| ev.changed_local().and_then(|l| facts.bindings.locals.get(&l).cloned())),
        _ => None,
    };
    // A struct's drop ends its field columns too: a field that
    // needs drop is dropped with it, any other goes out of scope
    // (only where the field still holds a value: the selection
    // rule needs a change or a value).
    let field_ends: Vec<(String, EffectKind)> = match (&ev.fact, &path_column) {
        // (A whole move moves its fields with it: `r` returned
        // takes `r.0` and `r.1` along.)
        (Fact::Move { path, .. }, Some(parent)) if path.trim_start_matches('*') == parent => {
            let prefix = format!("{parent}.");
            facts.columns.iter().filter(|c| c.name.starts_with(&prefix) && Some(c.local) == ev.changed_local())
                .map(|c| (c.name.clone(), EffectKind::Move)).collect()
        }
        // (A new whole value gives its fields new values: the
        // table's field cells don't take it, `p.taken = Guard(…)`
        // leaves `p.taken.0` moved there; `reinit_fields` sets
        // them.)
        (Fact::Init { path, .. }, Some(parent)) if path.trim_start_matches('*') == parent => {
            let prefix = format!("{parent}.");
            facts.columns.iter().filter(|c| c.name.starts_with(&prefix) && Some(c.local) == ev.changed_local())
                .map(|c| (c.name.clone(), EffectKind::Init)).collect()
        }
        // (A replacement's drop of the old value, `*b = (…)`,
        // ends nothing: a field with no drop glue is just
        // overwritten, and the new value's init gives it its own.)
        (Fact::Drop { at_reassign, .. }, Some(parent)) => {
            let prefix = format!("{parent}.");
            facts.columns.iter().filter(|c| c.name.starts_with(&prefix) && Some(c.local) == ev.changed_local())
                .filter(|c| !*at_reassign || c.needs_drop)
                .map(|c| (c.name.clone(), if c.needs_drop { EffectKind::Drop } else { EffectKind::StorageDead })).collect()
        }
        _ => Vec::new(),
    };
    for &index in found {
        if matches!(ev.fact, Fact::Init { reassign: true, .. }) {
            let at = ev.occurrence.at;
            let data = &body[at.block];
            let destination = match data.statements.get(at.statement_index).map(|s| &s.kind) {
                Some(StatementKind::Assign(assign)) => Some(assign.0),
                None => match &data.terminator().kind {
                    TerminatorKind::Call { destination, .. } => Some(*destination),
                    _ => None,
                },
                _ => None,
            };
            if let Some(destination) = destination {
                // (A store into a part leaves the rest of the place
                // as it was: the place itself isn't reassigned.)
                if !destination.projection.is_empty() {
                    if let (Some(root), Some((part, true))) = (facts.bindings.locals.get(&destination.local),
                        resolved_place_label(tcx, body, facts, destination)) {
                        ctx.part_assignments.entry(index).or_default().insert(root.clone(), part);
                    }
                }
                let assigned = ctx.reassignments.entry(index).or_default();
                if destination.projection.is_empty() {
                    assigned.extend(facts.bindings.locals.get(&destination.local).cloned());
                }
                let slot = PlaceId::new(tcx, destination);
                // Replacing an aggregate assigns its owned fields too,
                // but does not write through a pointer or prove a variant.
                assigned.extend(facts.projected_columns.iter()
                    .filter(|(part, _)| slot.contains(part)
                        && part.projection[slot.projection.len()..].iter().all(|step| matches!(step,
                            crate::facts::schema::EndProjection::Field(_) | crate::facts::schema::EndProjection::Index(_)
                            | crate::facts::schema::EndProjection::ConstantIndex { .. })))
                    .map(|(_, column)| column.clone()));
            }
        }
        if let Fact::Drop { how, at_reassign, .. } = &ev.fact {
            for place in &places {
                ctx.drops.entry(index).or_default().push((place.clone(), ev.changed_local(),
                    DropEffect { how: *how, at_reassign: *at_reassign,
                        flag: facts.drop_flags.contains(&ev.location)
                            || facts.drop_part_flags.contains(&(ev.location, place.clone())),
                        occurrence: ev.occurrence, place: ev.place.clone(), route: ev.drop_route }));
            }
        }
        for place in &places {
            let local = ev.changed_local().filter(|_| path_column.as_ref() == Some(place));
            by_sample.entry(index).or_default().push((place.clone(), kind, local));
            ctx.sample_ids.entry(index).or_default().push((place.clone(), local, id));
        }
        for (field, end) in &field_ends {
            if *end == EffectKind::Drop {
                if let Fact::Drop { how, at_reassign, .. } = &ev.fact {
                    ctx.drops.entry(index).or_default().push((field.clone(), ev.changed_local(),
                        DropEffect { how: *how, at_reassign: *at_reassign,
                            flag: facts.drop_flags.contains(&ev.location)
                                || facts.drop_part_flags.contains(&(ev.location, field.clone())),
                            occurrence: ev.occurrence, place: ev.place.clone(), route: ev.drop_route }));
                }
            }
            by_sample.entry(index).or_default().push((field.clone(), *end, ev.changed_local()));
            // (The field's end is its parent's effect: one identity.)
            ctx.sample_ids.entry(index).or_default().push((field.clone(), ev.changed_local(), id));
            inherited_ends.insert((index, field.clone()));
            if *end == EffectKind::Init { reinit_fields.insert((index, field.clone())); }
        }
    }
    let row = samples[found[0]].row;
    let end = release_ends::resolve(tcx, body, bwf, facts, table, function, ev,
        found[0], row, &mut end_liveness, &runs, &sample_of, continued, &flow).map(|end| {
            let index = end_occurrences.len();
            end_occurrences.push(EndOccurrence { columns: places.clone(), effect: Some(EffectIx(id as u32)), ..end });
            index
        });
    // The same occurrence drawn at another sample (a loop's exit is
    // sampled at its head and at its closing row): an end record of
    // its own there, resolved on that mark. The arrow stays with
    // the first.
    if end.is_some() {
        for &other in &found[1..] {
            if let Some(more) = release_ends::resolve(tcx, body, bwf, facts, table, function, ev,
                other, samples[other].row, &mut end_liveness, &runs, &sample_of, continued, &flow) {
                end_occurrences.push(EndOccurrence { columns: places.clone(), effect: Some(EffectIx(id as u32)), ..more });
            }
        }

    }
    Some(MatchedRowFact { found, id, row, end })
}

/// Stage 4b: emits borrow, release, move, and copy arrows and arrow records for a
/// matched `RowFact` produced by `process_row_fact_samples`.
fn emit_row_fact_arrows<'a, 'tcx>(
    bctx: &BuildCtx<'a, 'tcx>,
    st: &mut BuildState<'a, 'tcx>,
    ev: &crate::facts::schema::Ev,
    matched: MatchedRowFact<'_>,
) {
    let tcx = bctx.tcx;
    let body = bctx.body;
    let bwf = bctx.bwf;
    let facts = bctx.facts;
    let flow = &bctx.prep.flow;
    let samples = &bctx.prep.samples[..];
    let spelling = &bctx.scan.spelling;
    let runs = &bctx.scan.runs;
    let typing_env = bctx.scan.typing_env;
    let return_is_unit = bctx.scan.return_is_unit;
    let macro_site_at = &bctx.scan.macro_site_at;
    let statics = &bctx.scan.statics;
    let sample_of = &bctx.scan.sample_of;
    let MatchedRowFact { found, id, row, end } = matched;
    // An infeasible release cannot supply a give-back arrow either.
    if end.is_some_and(|i| st.end_occurrences[i].excluded_issue) { return; }
    let stored_through = &mut st.stored_through;
    let arrows = &mut st.arrows;
    let arrow_records = &mut st.arrow_records;
    let borrow_consumers = &mut st.borrow_consumers;
    let release_samples = &mut st.release_samples;
    let end_occurrences = &mut st.end_occurrences;
    let record_locs = &mut st.record_locs;
    let ctx = &st.ctx;
    // R6 (lfP): a loan stored into one drawn field of the holder,
    // `p = P { a: &z, b: &z }`, is released by that field, p.a
    // and p.b each with an arrow of its own, never by the whole
    // p for both (D23: the place that keeps the reference).
    let field_holder = |place: &EndPlace| -> Option<PlaceId> {
        let Fact::BorrowEnd { loan, .. } = &ev.fact else { return None };
        let info = facts.loans.iter().find(|i| i.loan == *loan)?;
        let [store] = info.holder_stores.as_slice() else { return None };
        (store.complete && store.place.local == place.local
            && store.place.projection.len() > place.projection.len()
            && store.place.projection.starts_with(&place.projection)
            && store.place.projection.iter().all(|p| matches!(p, EndProjection::Field(_)))
            && facts.columns.iter().any(|c| c.place == store.place.id())
            // (Nothing else writes the field, or the whole value,
            // after the store: the field still holds the loan.)
            && !assigned_between(body, Local::from_usize(place.local), store.occurrence.at, ev.occurrence.at)
            && !body.basic_blocks.iter_enumerated().any(|(bb, data)| data.statements.iter().enumerate().any(|(i, st)|
                rustc_middle::mir::Location { block: bb, statement_index: i } != store.occurrence.at
                && matches!(&st.kind, StatementKind::Assign(a) if a.0.local.index() == store.place.local
                    && !a.0.projection.is_empty() && PlaceId::new(tcx, a.0).projection.starts_with(&store.place.projection)))))
            .then(|| store.place.id())
    };
    let holder = || end.and_then(|i| match &end_occurrences[i].endpoint {
        EndEndpoint::Holder(place) => Some(Endpoint::Place(field_holder(place).unwrap_or_else(|| place.id()))),
        EndEndpoint::LenderOnly => None,
    });
    let lender = |loan| facts.loans.iter().find(|info| info.loan == loan)
        .and_then(|info| release_lender(tcx, body, bwf, facts, info, ev.occurrence.at).map(|l| match l {
            // R6 (lfP): a reborrow of what a reference points to,
            // `*returned` with `returned = &q`, is a loan of that
            // column's place: its release goes to the root lender
            // column, when the reference's own loan of it ends
            // here too (else the root stays restricted by it, and
            // the reborrow's end is "the data behind returned").
            Lender::Deref(through) => info.lender_local
                .filter(|_| borrowed_place(tcx, body, bwf, info).is_some_and(|p| p.projection.as_slice() == [ProjectionElem::Deref]))
                .zip(info.issue)
                .and_then(|(local, issue)| argument_referent(tcx, body, &flow, Place::from(local), issue)
                    .filter(|p| p.projection.is_empty())
                    // (Or the reference a call returned into an
                    // immutable binding, whose return lender the
                    // callee's body proves: `returned = just_return(.., &q)`.)
                    .or_else(|| (body.local_decls[local].mutability == rustc_middle::mir::Mutability::Not).then(|| facts.call_relationships.calls.iter()
                        .find(|c| c.holders.as_ref().and_then(|h| h.result.as_ref())
                            .is_some_and(|r| r.destination.local == local.index() && r.destination.projection.is_empty())))
                        .flatten().and_then(|c| c.return_lender.as_ref())
                        .filter(|l| l.projection.is_empty())
                        .map(|l| Place::from(Local::from_usize(l.local))))
                    // (`*returned` is q's place itself: the same type,
                    // not a view of q's data, `*first3: str` of a String.)
                    .filter(|p| tcx.erase_and_anonymize_regions(p.ty(body, tcx).ty)
                        == tcx.erase_and_anonymize_regions(tcx.mk_place_deref(Place::from(local)).ty(body, tcx).ty)))
                .filter(|p| p.projection.is_empty())
                .filter(|p| info.made_through.iter().any(|m| facts.loans.iter().any(|o| o.loan == *m
                    && o.lender_local == Some(p.local) && o.end_lines.contains(&row))))
                .filter(|p| facts.bindings.locals.contains_key(&p.local))
                .map(|p| Endpoint::Place(PlaceId::new(tcx, p)))
                .map_or(Lender::Deref(through), Lender::Column),
            l => l,
        }));
    let dest_endpoint = |dest: &crate::facts::schema::FactDest| -> Endpoint {
        match dest {
            crate::facts::schema::FactDest::Place(p) | crate::facts::schema::FactDest::ClosurePlace(p) => Endpoint::Place(p.clone()),
            crate::facts::schema::FactDest::Temporary(p) => Endpoint::Temporary(p.clone()),
            crate::facts::schema::FactDest::Call(at) => bctx.call_endpoint(*at),
            crate::facts::schema::FactDest::ClosureCall(at) => Endpoint::ClosureCall(*at),
            crate::facts::schema::FactDest::Macro(at) => Endpoint::CallSite(*macro_site_at.get(at).unwrap_or(at)),
            crate::facts::schema::FactDest::Return => Endpoint::Caller,
            crate::facts::schema::FactDest::Scrutinee(kind) => Endpoint::Scrutinee(*kind),
            crate::facts::schema::FactDest::Operand(at) => Endpoint::Operand(*at),
        }
    };
    let place_endpoint = |place: &PlaceId| -> Endpoint {
        if let Some(&def) = statics.get(&place.local) {
            Endpoint::Static(def)
        } else if facts.bindings.locals.contains_key(&place.local) || facts.column(place).is_some() {
            Endpoint::Place(place.clone())
        } else {
            Endpoint::Temporary(place.clone())
        }
    };
    let transfer = || -> Option<(Endpoint, Endpoint)> {
        match &ev.fact {
            Fact::Move { .. } | Fact::Copy { .. } => {
                let from = place_endpoint(ev.place.as_ref()?);
                let to = dest_endpoint(ev.dest.as_ref()?);
                Some((from, to))
            }
            Fact::Borrow { loan, .. } => {
                let from = facts.loans.iter().find(|info| info.loan == *loan)
                    .and_then(|info| borrowed_place(tcx, body, bwf, info).map(|bp| {
                        let written = crate::facts::place_wording::coerced_from(tcx, body, bp)
                            .filter(|_| spelling.is_deref_coercion(body, ev.occurrence.at)).unwrap_or(bp);
                        let pid = PlaceId::new(tcx, written);
                        if facts.bindings.locals.contains_key(&pid.local) || facts.column(&pid).is_some() {
                            Endpoint::Place(pid)
                        } else {
                            place_endpoint(&PlaceId::new(tcx, bp))
                        }
                    }))
                    .or_else(|| ev.place.as_ref().map(&place_endpoint))?;
                let to = if ev.loan_holders.len() == 1 {
                    Endpoint::Place(ev.loan_holders.iter().next().unwrap().clone())
                } else if ev.loan_holders.len() > 1 {
                    let initial = facts.loans.iter().find(|info| info.loan == *loan)
                        .and_then(|info| info.initial_holder.as_ref());
                    let mut hs: Vec<PlaceId> = Vec::with_capacity(ev.loan_holders.len());
                    if let Some(init) = initial.filter(|p| ev.loan_holders.contains(*p)) {
                        hs.push(init.clone());
                    }
                    for p in &ev.loan_holders {
                        if !hs.contains(p) { hs.push(p.clone()); }
                    }
                    Endpoint::Holders(hs)
                } else {
                    dest_endpoint(ev.dest.as_ref()?)
                };
                Some((from, to))
            }
            _ => None,
        }
    };
    if let Some(mut a) = arrow(&ev.fact, row, transfer, holder, lender).filter(|_| runs.contains(&ev.occurrence.at.block)) {
        // (A borrow whose reference is stored through another
        // reference into a column's data, `*refs.get_mut(0).unwrap()
        // = &t1`: that column holds it.)
        if let (Fact::Borrow { loan, .. }, Arrow::Borrow { holder, .. }) = (&ev.fact, &mut a) {
            if matches!(holder, Endpoint::Temporary(_)) {
                if let Some((column, target)) = facts.loans.iter().find(|l| l.loan == *loan)
                    .and_then(|l| stored_through_reference(tcx, body, facts, &flow, l.issue?, l.lender_local)) {
                    *holder = Endpoint::Place(column);
                    stored_through.insert(*loan, target);
                }
            }
        }
        // (A loan lent again where this path joins one that still
        // carries it: its end is stated on the lender's and holder's
        // marks, with the join, not by a release arrow to the lender.)
        if end.is_some_and(|i| !matches!(end_occurrences[i].reason, EndReason::LoanEnds) || !end_occurrences[i].rejoins.is_empty()) {
            if let Arrow::Release { lender, .. } = &mut a { *lender = None; }
        }
        // T3: a Borrow statement whose MIR LHS is directly `_0`
        // (`_0 = &(*_1)` in `fn downgrade(s: &mut i32) -> &i32 { s }`)
        // returns that reborrow to the caller even when `Fact::Borrow`
        // named another holder.
        let assigns_return = body.basic_blocks.get(ev.occurrence.at.block)
            .and_then(|d| d.statements.get(ev.occurrence.at.statement_index))
            .is_some_and(|st| matches!(&st.kind, StatementKind::Assign(asg) if asg.0.local == rustc_middle::mir::RETURN_PLACE));
        let mut forced_transfer = None;
        if let (Fact::Borrow { kind, .. }, true) = (&ev.fact, assigns_return && !return_is_unit) {
            if let Arrow::Borrow { lender, row, .. } = a {
                a = Arrow::Return { from: lender, row };
                forced_transfer = Some(if *kind == FactBorrowKind::Mut { "mut" } else { "shared" });
            }
        }
        // T2 + projected loans through `&mut`: resolve projected
        // sources (`(opt as Some).0`, `br[_]`, `(*o).0`, `(*self).other`)
        // to their base column using exact MIR `Place` lookup; the
        // `ArrowRecord` keeps `place_label` and `projected = true`.
        let resolved_source = match &ev.fact {
            Fact::Move { .. } | Fact::Copy { .. } => fact_transfer(tcx, body, ev)
                .and_then(|(p, _)| facts.column(&PlaceId::new(tcx, p)).map(|c| c.place.clone()))
                .or_else(|| ev.changed_local().filter(|l| facts.bindings.locals.contains_key(l)).map(PlaceId::local)),
            Fact::Borrow { loan, .. } => facts.loans.iter().find(|info| info.loan == *loan)
                .and_then(|info| borrowed_place(tcx, body, bwf, info)
                    .and_then(|p| facts.column(&PlaceId::new(tcx, p)).map(|c| c.place.clone()))
                    .or_else(|| info.lender_place.as_ref().and_then(|p| facts.column(p)).map(|c| c.place.clone()))),
            _ => None,
        };
        if let Some(base_col) = resolved_source {
            match &mut a {
                Arrow::Move { from, .. } | Arrow::Copy { from, .. } | Arrow::Return { from, .. }
                    if !from.is_call() && !from.place().is_some_and(|p| facts.columns.iter().any(|c| c.place == *p)) =>
                {
                    *from = Endpoint::Place(base_col);
                }
                Arrow::Borrow { lender, .. }
                    if !lender.is_call() && !lender.place().is_some_and(|p| facts.columns.iter().any(|c| c.place == *p)) =>
                {
                    *lender = Endpoint::Place(base_col);
                }
                _ => {}
            }
        }
        let edge = ev.occurrence.successor.map(|to| MirEdge { from: ev.occurrence.at, to });
        let mut rec = bctx.record(&a, Some(ev.occurrence.at), edge, forced_transfer);
        rec.operand_of = staged_operand_call(body, facts, &flow, ev.occurrence.at);
        let consumers: BTreeSet<_> = rec.operand_of.iter().filter_map(|(occurrence, _)| {
            let TerminatorKind::Call { func, .. } = &body[occurrence.at.block].terminator().kind else { return None };
            // Autoderef/index calls produce a staged operand. The
            // argument store belongs to its eventual consuming call.
            if matches!(call_protocol(tcx, func), Some("deref" | "index")) { return None; }
            crate::facts::call_relationships::CallId::at(body, occurrence.at)
        }).collect();
        if consumers.len() == 1 { rec.consumer_id = consumers.first().copied(); }
        if rec.consumer_id.is_none() && matches!(ev.fact, Fact::Borrow { .. }) {
            rec.consumer_id = *borrow_consumers.entry(ev.occurrence.at).or_insert_with(|| {
                // Follow the freshly issued reference through MIR
                // staging and aggregates, stopping at named bindings
                // and ordinary call results. Conditional operands can
                // reach their consumer in another basic block.
                let calls: BTreeSet<_> = facts.call_relationships.calls.iter().filter_map(|call| {
                    let at = call.location;
                    let TerminatorKind::Call { func, args, .. } = &body[at.block].terminator().kind else { return None };
                    if matches!(call_protocol(tcx, func), Some("deref" | "index")) { return None; }
                    args.iter().filter_map(|arg| arg.node.place())
                        .any(|place| flow.flow.carries(place, at, ev.occurrence.at, flow.stop()))
                        .then(|| crate::facts::call_relationships::CallId::at(body, at)).flatten()
                }).collect();
                (calls.len() == 1).then(|| *calls.first().unwrap())
            });
        }
        if let Some(end) = end {
            rec.ends.push(end);
            rec.from_places = end_occurrences[end].holders.iter().filter_map(|h| facts.column(&h.place.id())).map(|c| c.place.clone()).collect();
            rec.to_places = end_occurrences[end].borrowed.as_ref().and_then(|p| facts.column(p)).map(|c| c.place.clone()).into_iter().collect();
            release_samples.insert(arrow_records.len(), found[0]);
            let sample = &samples[found[0]];
            rec.release_leg = Some(leg_label(&sample.leg));
            rec.release_condition = Some(release_condition(tcx, body, ev.occurrence.at, &sample.leg));
            rec.release_holder_proven = end_occurrences[end].holders.iter().any(|h| h.live && h.proven);
            rec.release_remaining = end_occurrences[end].remaining.iter().flatten().map(|l| l.loan).collect();
        }
        rec.effect = Some(ctx.ids[id].0.clone());
        if matches!(ev.fact, Fact::Move { .. } | Fact::Copy { .. }) && fact_transfer(tcx, body, ev).is_none() {
            if let Some(place) = &ev.place {
                rec.source_place = Some(place.clone());
                rec.from_places = source_place_columns(facts, place);
                rec.from_columns = rec.from_places.iter().filter_map(|p| facts.column(p)).map(|c| c.name.clone()).collect();
                rec.projected = !place.projection.is_empty();
                rec.place_label = match &ev.fact { Fact::Move { path, .. } | Fact::Copy { path, .. } => Some(path.clone()), _ => None };
            }
        }
        if let Some(destination) = &ev.destination {
            rec.destination_place = Some(destination.clone());
            rec.to_places = facts.drawn_column(destination).map(|c| c.place.clone()).into_iter().collect();
        }
        if let Some((place, transfer)) = fact_transfer(tcx, body, ev)
            .filter(|_| matches!(ev.fact, Fact::Move { .. } | Fact::Copy { .. })) {
            let resolved = resolved_place_label(tcx, body, facts, place);
            rec.place = Some(format!("{place:?}"));
            rec.source_place = Some(bctx.source_place(place, ev.occurrence.at));
            rec.place_label = resolved.as_ref().map(|(l, _)| l.clone());
            rec.place_words = record_place_phrase(tcx, body, facts, place);
            rec.payload_label = (ev.occurrence.at.statement_index < body[ev.occurrence.at.block].statements.len())
                .then(|| payload_phrase(tcx, body, facts, place)).flatten();
            rec.projected = resolved.is_some_and(|(_, proj)| proj);
            rec.from_columns = source_columns(tcx, facts, place);
            rec.from_places = source_column_places(tcx, facts, place);
            rec.transfer = forced_transfer.unwrap_or(transfer);
            if rec.transfer == "capture" { rec.capture_call = capture_call(body, facts, ev.occurrence.at); }
            rec.value_type = Some(crate::facts::semantics::ValueType::of(tcx, typing_env, place.ty(body, tcx).ty));
            rec.copy_value = rec.value_type.map(|t| t.copy);
        }
        if let Fact::Borrow { loan, .. } | Fact::BorrowEnd { loan, .. } | Fact::HoldEnd { loan, .. } = ev.fact {
            rec.loan = Some(loan);
            if matches!(ev.fact, Fact::Borrow { .. }) {
                if let Some(info) = facts.loans.iter().find(|info| info.loan == loan) {
                    rec.place_words = info.reference_phrase.clone().or(rec.place_words);
                    rec.destination_place = info.initial_holder.clone().or(rec.destination_place);
                    rec.to_places = info.initial_holder.as_ref().and_then(|p| facts.column(p)).map(|c| c.place.clone()).into_iter().collect();
                }
            }
            rec.coercion_input = matches!(ev.fact, Fact::Borrow { .. }) && facts.loans.iter()
                .find(|info| info.loan == loan).is_some_and(|info| info.reference_targets.values()
                    .any(|target| *target == crate::facts::ReferenceTarget::Coerced));
            // (D36: `x = y;` of a shared reference: the copy the
            // student wrote, where MIR reborrows `*y` at a coercion
            // site. The holder keeps it whole, as a binding.)
            if let (Fact::Borrow { .. }, Arrow::Borrow { holder, .. }) = (&ev.fact, &a) {
                let x = holder.place().and_then(|hp| {
                    facts.loans.iter().find(|info| info.loan == loan).and_then(|info| info.holder_stores.iter()
                        .find(|s| s.place.id() == *hp && s.place.projection.is_empty()
                            && facts.bindings.locals.contains_key(&Local::from_usize(s.place.local))))
                        .map(|s| Local::from_usize(s.place.local))
                });
                rec.copied_reference = spelling.implicit_shared_copy(tcx, body, ev.occurrence.at)
                    .filter(|y| Some(*y) != x)
                    .and_then(|y| Some((facts.bindings.locals.get(&y)?.clone(), y, x?)));
            }
        }
        if matches!(a, Arrow::Return { .. }) && matches!(rec.transfer, "shared" | "mut") {
            rec.copy_value = Some(true);
            // (bkfix 11, D36: a whole shared reference returned as
            // written, `largest`, where MIR reborrows `*largest`:
            // the caller gets a copy of it.)
            if rec.transfer == "shared" {
                rec.copied_reference = spelling.implicit_shared_copy(tcx, body, ev.occurrence.at)
                    .and_then(|y| Some((facts.bindings.locals.get(&y)?.clone(), y, rustc_middle::mir::RETURN_PLACE)));
            }
        }
        // (bk1 W4: a loan a `match`'s or `if let`'s scrutinee takes,
        // `match &opt`: each arm binding that reborrows through it
        // gets the borrow where it is bound, on its own arm.)
        let scrutinee_lender = match (&ev.fact, &a) {
            (Fact::Borrow { .. }, Arrow::Borrow { lender, holder: Endpoint::Scrutinee(_), .. }) => Some(lender.clone()),
            _ => None,
        };
        let loan_kind = match &a { Arrow::Borrow { kind, .. } => *kind, _ => "shared" };
        arrow_records.push(rec);
        record_locs.push(Some(ev.occurrence.at));
        arrows.push(a);
        if let (Some(lender), Fact::Borrow { loan, .. }) = (scrutinee_lender, &ev.fact) {
            // (The scrutinee's reference, the issue's own place, and
            // each binding store that reborrows through it.)
            let scrutinee = body[ev.occurrence.at.block].statements.get(ev.occurrence.at.statement_index).and_then(|st| match &st.kind {
                StatementKind::Assign(asg) if matches!(asg.1, Rvalue::Ref(..)) => asg.0.as_local(),
                _ => None,
            });
            let stores: Vec<(rustc_middle::mir::Location, Local)> = scrutinee.into_iter().flat_map(|tmp| body.basic_blocks.iter_enumerated()
                .filter(|(bb, data)| !data.is_cleanup && runs.contains(bb))
                .flat_map(move |(block, data)| data.statements.iter().enumerate().filter_map(move |(statement_index, st)| match &st.kind {
                    StatementKind::Assign(asg) if matches!(&asg.1, Rvalue::Ref(_, _, p)
                        if p.local == tmp && p.projection.first() == Some(&ProjectionElem::Deref)) =>
                        asg.0.as_local().map(|l| (rustc_middle::mir::Location { block, statement_index }, l)),
                    _ => None,
                }))).collect();
            for (at, local) in stores {
                if !facts.bindings.locals.contains_key(&local) { continue; }
                let Some(&sample) = sample_of.get(&SegmentPoint::After(at)).and_then(|f| f.first()) else { continue };
                let arrow = Arrow::Borrow { lender: lender.clone(), holder: Endpoint::Place(PlaceId::local(local)), kind: loan_kind, row: samples[sample].row };
                if arrows.contains(&arrow) { continue; }
                let mut rec = bctx.record(&arrow, Some(at), None, Some(if loan_kind == "mut" { "mut" } else { "shared" }));
                rec.loan = Some(*loan);
                rec.to_places = vec![PlaceId::local(local)];
                rec.destination_place = Some(PlaceId::local(local));
                rec.effect = Some(ctx.ids[id].0.clone());
                arrow_records.push(rec);
                record_locs.push(Some(at));
                arrows.push(arrow);
            }
        }
    }
}

/// Stage 5: emits arrows for element transfers, source-side transfers, MIR return
/// terminators, temporary place creations, and writes/owner-writes/payload-borrows,
/// returning the set of temporary element-source places referenced by arrows.
fn collect_element_temp_and_write_effects<'a, 'tcx>(
    bctx: &BuildCtx<'a, 'tcx>,
    st: &mut BuildState<'a, 'tcx>,
) -> (BTreeSet<PlaceId>, BTreeSet<Local>) {
    let body = bctx.body;
    let facts = bctx.facts;
    let samples = &bctx.prep.samples[..];
    let runs = &bctx.scan.runs;
    let body_id = &bctx.scan.body_id;
    let sample_of = &bctx.scan.sample_of;
    let transfers = &st.transfers;
    let by_sample = &mut st.by_sample;
    let inherited_ends = &mut st.inherited_ends;
    let extra = &mut st.extra;
    let coverage = &mut st.coverage;
    let arrows = &mut st.arrows;
    let arrow_records = &mut st.arrow_records;
    let record_locs = &mut st.record_locs;
    let ctx = &mut st.ctx;
    let mut effects = &mut st.effects;
    let writes = &mut st.writes;
    // (bk1 lost arrows: a `for` loop over a collection it takes by value,
    // `for s in v`, gives its binding each element of `v` (the iterator
    // storage proves it, `transfers::collect`). The calls that carry it,
    // `into_iter` and `next`, are the desugaring's (D13), so no fact
    // arrow is drawn; the transfer the student wrote is drawn from the
    // collection's column, as a `for` over `&v` draws its borrow.)
    // (The loop iterators the elements are drawn from, by compiler place.)
    let mut element_sources: BTreeSet<PlaceId> = BTreeSet::new();
    for t in transfers.iter().filter(|t| matches!(t.how, "move" | "copy") && !t.staged && !t.reference) {
        let Some(iter) = facts.iterators.iter().find(|it| it.bindings.iter().any(|b|
            b.at == t.at && b.local == t.local && b.part.as_deref() == Some(""))) else { continue };
        let Some(head) = iter.head.as_ref().and_then(|head| facts.column(&head.place.id())) else { continue };
        if !runs.contains(&t.at.block) { continue; }
        let Some(&sample) = sample_of.get(&SegmentPoint::After(t.at)).and_then(|f| f.first()) else { continue };
        let row = samples[sample].row;
        // (The elements come out of the loop's iterator, which the
        // collection was moved into: where the iterator has a column,
        // the arrow leaves it, not the collection's column, which no
        // longer holds them. The record's source place is the
        // iterator's, which the renderer draws on its column.)
        let iterator = Some(PlaceId::local(iter.storage))
            .filter(|iterator| facts.temps.iter().any(|temp| temp.local == iterator.local && temp.has_cells())
                && facts.temporary_places().contains(iterator));
        let from = iterator.as_ref().map_or_else(|| Endpoint::Place(head.place.clone()), |it| Endpoint::Temporary(it.clone()));
        let to_place = t.proof.store.as_ref().and_then(|p| facts.column(p)).map(|c| c.place.clone())
            .unwrap_or_else(|| PlaceId::local(t.local));
        let to = Endpoint::Place(to_place);
        let arrow = if t.how == "copy" { Arrow::Copy { from: from.clone(), to: to.clone(), row } }
            else { Arrow::Move { from: from.clone(), to: to.clone(), row } };
        if arrows.iter().any(|a| matches!(a, Arrow::Move { to: existing, row: r, .. } | Arrow::Copy { to: existing, row: r, .. } if *existing == to && *r == row)) { continue; }
        let mut rec = bctx.record(&arrow, Some(t.at), None, Some(t.how));
        rec.projected = true;
        rec.payload_label = Some(t.source_phrase.clone());
        match iterator {
            Some(iterator) => {
                element_sources.insert(iterator.clone());
                rec.from_places = vec![iterator.clone()];
                rec.source_place = Some(iterator);
            }
            None => {
                rec.from_places = vec![head.place.clone()];
                rec.from_columns = vec![head.name.clone()];
            },
        }
        arrow_records.push(rec);
        record_locs.push(Some(t.at));
        arrows.push(arrow);
    }
    // A transferred projected operand acts on its actual source column
    // even when its exact subplace has no column. This explanatory effect
    // does not turn a field transfer into a whole-owner move. Attach by
    // occurrence, so two field reads on one row both survive.
    for transfer in transfers.iter().filter(|t| t.source_side) {
        if let Some(found) = sample_of.get(&SegmentPoint::After(transfer.at)) {
            let kind = EffectKind::ValueTransfer;
            for &index in found {
                // An existing effect already supplies the boundary. In
                // particular, keep terminal moves as moves: an extra
                // explanatory effect would make the renderer treat them
                // as continuing through a branch join.
                if by_sample.get(&index).into_iter().flatten().any(|(column, effect, local)|
                    column == &transfer.column && local.is_none_or(|l| l == transfer.local)
                        && !matches!(effect, EffectKind::StorageDead | EffectKind::ScopeEnd)) { continue; }
                by_sample.entry(index).or_default().push((transfer.column.clone(), kind, Some(transfer.local)));
            }
        }
    }
    // A column's storage ending is an effect on it too (`StorageDead`,
    // which the facts list only when drop glue runs).
    for (block, data) in body.basic_blocks.iter_enumerated() {
        if data.is_cleanup { continue; }
        for (statement_index, stmt) in data.statements.iter().enumerate() {
            let StatementKind::StorageDead(local) = stmt.kind else { continue };
            let Some(name) = facts.bindings.locals.get(&local) else { continue };
            let at = rustc_middle::mir::Location { block, statement_index };
            coverage.effects += 1;
            // D9: a storage end ends a Copy value's or a reference's
            // line on the line the compiler ends its storage, with no
            // drop (a needs-drop value's Drop is its own fact).
            let (hir, ancestors) = bctx.label_of(at);
            push_effect(&mut effects, ModelEffect { place: name.clone(), kind: "ScopeEnd", row: bctx.line_of(stmt.source_info.span), hir, ancestors });
            let cleanup = bctx.cleanup_rows(at);
            if sample_of.get(&SegmentPoint::Before(at)).is_none() && !cleanup.is_empty() {
                coverage.placed += 1;
                // (Task C: a storage end with no sample has its `EffectId`
                // too, so the cleanup site shown on its scope's rows names
                // the MIR statement it stands for, and which exit runs it.)
                let id = ctx.ids.len();
                let edge = if runs.contains(&block) { EdgeKind::Runtime } else { EdgeKind::CheckedOnly };
                ctx.ids.push((EffectId { body: body_id.clone(), occurrence: Occurrence { at, exit: None, successor: None },
                    slot: EffectSlot::Place(PlaceId { local, projection: Vec::new() }), role: EffectKind::StorageDead },
                    edge, (bctx.rpo_of(block), statement_index, 0)));
                extra.entry(name.clone()).or_default().extend(cleanup.iter().map(|&r| (r, EffectKind::StorageDead, "cleanup", Some(EffectIx(id as u32)))));
                continue;
            }
            match sample_of.get(&SegmentPoint::Before(at)) {
                Some(found) => {
                    coverage.placed += 1;
                    let id = ctx.ids.len();
                    let edge = if runs.contains(&block) { EdgeKind::Runtime } else { EdgeKind::CheckedOnly };
                    ctx.ids.push((EffectId { body: body_id.clone(), occurrence: Occurrence { at, exit: None, successor: None },
                        slot: EffectSlot::Place(PlaceId { local, projection: Vec::new() }), role: EffectKind::StorageDead },
                        edge, (bctx.rpo_of(block), statement_index, 0)));
                    // (The storage of the local's field columns ends
                    // with it: `copy.0` ends where `copy` does.)
                    let prefix = format!("{name}.");
                    let fields: Vec<String> = facts.columns.iter().filter(|c| c.local == local && c.name.starts_with(&prefix))
                        .map(|c| c.name.clone()).collect();
                    for &index in found {
                        by_sample.entry(index).or_default().push((name.clone(), EffectKind::StorageDead, Some(local)));
                        ctx.sample_ids.entry(index).or_default().push((name.clone(), Some(local), id));
                        for field in &fields {
                            ctx.sample_ids.entry(index).or_default().push((field.clone(), Some(local), id));
                            by_sample.entry(index).or_default().push((field.clone(), EffectKind::StorageDead, Some(local)));
                            inherited_ends.insert((index, field.clone()));
                        }
                    }
                }
                None => coverage.unplaced.push(Unplaced {
                    kind: EffectKind::StorageDead, row: 0, place: name.clone(), reason: "no MIR sample at the occurrence",
                }),
            }
        }
    }
    // A temporary's own place (`BodyFacts::temporary_places`) gets its
    // value at its MIR assignment (`TempInfo::created_at`) and loses it,
    // or a part of it, at each move out (`TempInfo::moves`): effects of
    // their own, so its line runs from its creation to its drop.
    let temp_places = facts.temporary_places();
    let mut created_temps: BTreeSet<Local> = BTreeSet::new();
    for temp in facts.temps.iter().filter(|t| t.has_cells()) {
        let root = PlaceId { local: temp.local, projection: Vec::new() };
        if !temp_places.contains(&root) { continue; }
        let creations = temp.created_at.iter().map(|&at| (at, root.clone(), EffectKind::Init));
        // (A move of a part acts on the part's own place, where the model
        // has one, and on the temporary's.)
        let moves = temp.moves.iter().flat_map(|m| [Some(m.from.clone()).filter(|p| *p != root && temp_places.contains(p)), Some(root.clone())]
            .into_iter().flatten().map(move |place| (m.at, place, EffectKind::Move)));
        for (at, place, kind) in creations.chain(moves).collect::<Vec<_>>() {
            let name = synthetic_name(&place);
            coverage.effects += 1;
            let Some(found) = sample_of.get(&SegmentPoint::After(at)) else {
                coverage.unplaced.push(Unplaced { kind, row: 0, place: name, reason: "no MIR sample at the occurrence" });
                continue;
            };
            coverage.placed += 1;
            if kind == EffectKind::Init { created_temps.insert(temp.local); }
            let (hir, ancestors) = bctx.label_of(at);
            push_effect(&mut effects, ModelEffect { place: name.clone(), kind: if kind == EffectKind::Init { "Init" } else { "Move" },
                row: samples[found[0]].row, hir, ancestors });
            let id = ctx.ids.len();
            let edge = if runs.contains(&at.block) { EdgeKind::Runtime } else { EdgeKind::CheckedOnly };
            ctx.ids.push((EffectId { body: body_id.clone(), occurrence: Occurrence { at, exit: None, successor: None },
                slot: EffectSlot::Place(place.clone()), role: kind }, edge, (bctx.rpo_of(at.block), at.statement_index, 0)));
            for &index in found {
                by_sample.entry(index).or_default().push((name.clone(), kind, Some(temp.local)));
                ctx.sample_ids.entry(index).or_default().push((name.clone(), Some(temp.local), id));
            }
        }
    }
    // Explicit writes from `facts.writes`, plus MIR indirect writes
    // through `&mut` references, carried into the model.
    for group in facts.writes.values() {
        for w in group {
            if !w.runs { continue; }
            writes.push(ModelWrite {
                row: w.row,
                at: w.at,
                dest: w.dest.as_ref().map(|d| d.name.clone()),
                through_ref: None,
                written_targets: Vec::new(),
                copy: w.copy,
                direct: w.direct,
                replacing_how: w.replacing.as_ref().map(|r| r.how),
            });
        }
    }
    (element_sources, created_temps)
}

/// Per-call metadata returned by `scan_mir_block_call_args` and consumed by
/// `scan_mir_block_call_return` for the same `TerminatorKind::Call`.
struct MirCallContext<'a, 'tcx> {
    at: Location,
    destination: &'a Place<'tcx>,
    args: &'a [rustc_span::Spanned<rustc_middle::mir::Operand<'tcx>>],
    fn_span: rustc_span::Span,
    target: &'a Option<rustc_middle::mir::BasicBlock>,
    call_occurrence: Occurrence,
    callee: String,
    row: usize,
    hir: String,
    ancestors: Vec<String>,
    to: Endpoint,
    call_runs: bool,
    protocol: Option<&'static str>,
    macro_internal: bool,
    ret_ty: rustc_middle::ty::Ty<'tcx>,
    unit_result: bool,
    ret_copy: bool,
}

/// Stage 6: walks every MIR basic block to emit assignment transfers, call argument
/// transfers, and call return-value transfers.
fn scan_mir_transfers_and_calls<'a, 'tcx>(bctx: &BuildCtx<'a, 'tcx>, st: &mut BuildState<'a, 'tcx>) {
    for (block, data) in bctx.body.basic_blocks.iter_enumerated() {
        if data.is_cleanup { continue; }
        scan_mir_block_assigns(bctx, st, block, data);
        if let Some(call_ctx) = scan_mir_block_call_args(bctx, st, block, data) {
            scan_mir_block_call_return(bctx, st, call_ctx);
        }
    }
}

/// Stage 6a: scans assignment statements in a single MIR basic block, recording writes,
/// model effects, and traced call-result or transfer arrows into columns and aggregates.
fn scan_mir_block_assigns<'a, 'tcx>(
    bctx: &BuildCtx<'a, 'tcx>,
    st: &mut BuildState<'a, 'tcx>,
    block: rustc_middle::mir::BasicBlock,
    data: &rustc_middle::mir::BasicBlockData<'tcx>,
) {
    let tcx = bctx.tcx;
    let body = bctx.body;
    let facts = bctx.facts;
    let flow = &bctx.prep.flow;
    let runs = &bctx.scan.runs;
    let typing_env = bctx.scan.typing_env;
    let arrows = &mut st.arrows;
    let arrow_records = &mut st.arrow_records;
    let record_locs = &mut st.record_locs;
    let samples = &bctx.prep.samples[..];
    let return_is_unit = bctx.scan.return_is_unit;
    let statics = &bctx.scan.statics;
    let synthetic_locals = &bctx.scan.synthetic_locals;
    let sample_of = &bctx.scan.sample_of;
    let ctx = &mut st.ctx;
    let mut effects = &mut st.effects;
    let writes = &mut st.writes;
    let owner_writes = &mut st.owner_writes;
    let payload_borrows = &mut st.payload_borrows;
    for (statement_index, stmt) in data.statements.iter().enumerate() {
        let StatementKind::Assign(assign) = &stmt.kind else { continue };
        let at = rustc_middle::mir::Location { block, statement_index };
        ctx.writes.entry(at).or_default().insert(assign.0.local);
        if runs.contains(&block) {
            if let Rvalue::Ref(_, kind, source) = assign.1 {
                if !matches!(kind, rustc_middle::mir::BorrowKind::Fake(_)) {
                    if let Some((column, label_phrase)) = column_of_place(tcx, facts, assign.0)
                        .zip(payload_phrase(tcx, body, facts, source))
                    {
                        payload_borrows.push(PayloadBorrow {
                            at: at, column, label: label_phrase,
                            mutable: matches!(kind, rustc_middle::mir::BorrowKind::Mut { .. }),
                        });
                    }
                }
            }
        }
        // Every operand and store of a drawn place is an effect on
        // its column (round C1): the facts record some of these only
        // for whole named places.
        let row = sample_of.get(&SegmentPoint::After(at)).map(|found| samples[found[0]].row)
            .unwrap_or_else(|| bctx.line_of(stmt.source_info.span));
        let mut found: Vec<(String, &'static str)> = Vec::new();
        for (place, kind) in statement_effects(&assign.1) {
            found.extend(place_columns(tcx, facts, &synthetic_locals, &statics, place).into_iter().map(|c| (c, kind)));
        }
        let lhs = assign.0;
        if let Some(&def) = statics.get(&lhs.local).filter(|_| !lhs.projection.is_empty()) {
            // A store into a static (`unsafe { COUNT = 1 }`).
            found.push((tcx.def_path_str(def), "Init"));
        } else if lhs.projection.first() == Some(&ProjectionElem::Deref) && body.local_decls[lhs.local].ty.is_ref() {
            // A store through a reference changes what it borrows.
            let targets = written_through(tcx, facts, &flow, lhs.local, at);
            found.extend(targets.iter().cloned().map(|c| (c, "Init")));
            if runs.contains(&block) {
                if let Some(ref_col) = facts.bindings.locals.get(&lhs.local).cloned() {
                    let is_copy = crate::facts::semantics::ValueType::of(tcx, typing_env, lhs.ty(body, tcx).ty).copy;
                    writes.push(ModelWrite {
                        row,
                        at: at,
                        dest: resolved_place_label(tcx, body, facts, lhs).map(|(l, _)| l),
                        through_ref: Some(ref_col),
                        written_targets: targets,
                        copy: is_copy,
                        direct: false,
                        replacing_how: None,
                    });
                } else if let Some(w) = owner_write(tcx, body, facts, &flow, lhs, at, row) {
                    found.extend(w.columns.iter().cloned().map(|c| (c, "Init")));
                    owner_writes.push(w);
                }
            }
        } else {
            found.extend(place_columns(tcx, facts, &synthetic_locals, &statics, lhs).into_iter().map(|c| (c, "Init")));
        }
        // Aggregate staging transfers have MIR identities even when
        // their temporary has no column. Record each operand separately;
        // the renderer can use a drawn temporary or the consuming mark.
        if runs.contains(&block) {
            let operands: Vec<_> = match &assign.1 {
                Rvalue::Use(op) => vec![(op, lhs)],
                Rvalue::Aggregate(kind, ops) if matches!(**kind, rustc_middle::mir::AggregateKind::Tuple)
                    || matches!(**kind, rustc_middle::mir::AggregateKind::Adt(def, ..) if tcx.adt_def(def).is_struct()) =>
                    ops.iter().enumerate().map(|(i, op)| (op, tcx.mk_place_field(lhs, i.into(), op.ty(body, tcx)))).collect(),
                _ => Vec::new(),
            };
            for (op, dest) in operands {
                let Some(source) = op.place() else { continue };
                let source_temp = facts.temporary(source.local).filter(|t| t.has_cells());
                let dest_temp = facts.temporary(dest.local).filter(|t| t.has_cells());
                let value_type = crate::facts::semantics::ValueType::of(tcx, typing_env, source.ty(body, tcx).ty);
                let copy = value_type.copy;
                let traced = traced_call(tcx, body, facts, &flow, source, at, None);
                // The result-transfer source below already follows
                // operands that reach a binding/call. This source fills
                // the remaining aggregate storage (including discarded
                // fields), not another route to the same consumer.
                let incoming = dest_temp.is_some() && !dest.projection.is_empty()
                    && traced.as_ref().is_some_and(|c| facts.value_flow.call_result_destinations(c.at).is_empty());
                let outgoing = source_temp.is_some() && !source.projection.is_empty()
                    && (traced.is_none() || matches!(assign.1, Rvalue::Aggregate(..)))
                    && facts.column(&PlaceId::new(tcx, dest)).is_some();
                if !incoming && !outgoing { continue; }
                let from = if incoming || outgoing && traced.is_some() { bctx.call_endpoint(traced.as_ref().unwrap().at) }
                    else { Endpoint::Temporary(PlaceId::new(tcx, Place::from(source.local))) };
                let to = facts.column(&PlaceId::new(tcx, dest)).map(|c| Endpoint::Place(c.place.clone()))
                    .unwrap_or_else(|| Endpoint::Temporary(PlaceId::new(tcx, Place::from(dest.local))));
                // An existing fact transfer can name this temporary
                // by its expression rather than its synthetic column.
                // Its MIR occurrence and source place still identify
                // the same operand; keep that record as the sole source.
                // (The same destination column, by its compiler place.)
                let dest_column = facts.column(&PlaceId::new(tcx, dest)).map(|c| &c.place);
                if outgoing && arrow_records.iter().any(|r|
                    r.effect.as_ref().is_some_and(|e| e.occurrence.at == at)
                    && r.source_place.as_ref() == Some(&bctx.source_place(source, at))
                    && matches!(&r.arrow, Arrow::Move { .. } | Arrow::Copy { .. })
                    && r.to_places.iter().any(|p| Some(p) == dest_column)) {
                    continue;
                }
                let arrow = if copy { Arrow::Copy { from, to, row } } else { Arrow::Move { from, to, row } };
                let mut rec = bctx.record(&arrow, Some(at), None, Some(if copy { "copy" } else { "move" }));
                rec.source_place = Some(bctx.source_place(source, at));
                rec.place = Some(format!("{source:?}"));
                rec.value_type = Some(value_type);
                rec.copy_value = Some(copy);
                rec.projected = !source.projection.is_empty();
                rec.destination_label = resolved_place_label(tcx, body, facts, dest).map(|p| place_wording::PlacePhrase::code(p.0));
                if let Some(traced) = traced.filter(|_| incoming || outgoing) {
                    rec.from_call = Some(traced.callee.clone());
                    rec.call = Some(traced.callee);
                    rec.edge = Some(MirEdge { from: traced.at, to: traced.target.start_location() });
                    rec.from_protocol = traced.protocol;
                    rec.call_result = Some(traced.origin);
                    rec.destination_temp = incoming.then(|| PlaceId::new(tcx, dest));
                }
                if outgoing && copy {
                    found.push((synthetic_name(&PlaceId::new(tcx, Place::from(source.local))), "Copy"));
                }
                arrow_records.push(rec);
                record_locs.push(Some(at));
                arrows.push(arrow);
            }
        }
        // T1d: pattern/field payload extracted from a temporary that
        // holds a call's result (`if let Some(s) = make().pop()`,
        // `if let Some(x) = o2.as_ref()`, `(_, n) = (z, make_q().name)`,
        // `if let [x, rest @ ..] = v.as_slice()`), with its exact part,
        // into a binding or (a part returned, `make().0`) to the caller.
        if runs.contains(&block) {
            let to_caller = lhs.local == rustc_middle::mir::RETURN_PLACE;
            let extracted = match &assign.1 {
                Rvalue::Use(rustc_middle::mir::Operand::Move(p) | rustc_middle::mir::Operand::Copy(p))
                    if !p.projection.is_empty() && !facts.bindings.locals.contains_key(&p.local) => Some((*p, None)),
                // A reference to part of what a returned reference points to.
                Rvalue::Ref(_, kind, p) if !matches!(kind, rustc_middle::mir::BorrowKind::Fake(_))
                    && p.projection.first() == Some(&ProjectionElem::Deref) && p.projection.len() > 1
                    && !facts.bindings.locals.contains_key(&p.local) =>
                    Some((*p, Some(if matches!(kind, rustc_middle::mir::BorrowKind::Mut { .. }) { "mut" } else { "shared" }))),
                _ => None,
            };
            let traced = extracted.and_then(|(p, borrowed)| traced_call(tcx, body, facts, &flow, p, at, borrowed));
            let extracted = extracted.map(|(p, _)| p);
            let dest_ep = if to_caller { (!return_is_unit).then_some(Endpoint::Caller) }
                else { facts.column(&PlaceId::new(tcx, lhs)).map(|c| Endpoint::Place(c.place.clone())) };
            if let (Some(traced), Some(dest_ep)) = (traced, dest_ep) {
                let TracedCall { at: call_at, callee, protocol: proto, target: target_bb, from_expansion: from_expn, origin } = traced;
                if !(from_expn && !callee.ends_with('!')) {
                    // (The transported value's exact type: a formed
                    // reference, not the value it reads.)
                    let value_type = crate::facts::semantics::ValueType::of(tcx, typing_env, lhs.ty(body, tcx).ty);
                    let is_copy = origin.borrow.is_some() || value_type.copy;
                    let from_ep = bctx.call_endpoint(call_at);
                    let arrow = if to_caller {
                        Arrow::Return { from: from_ep, row }
                    } else if is_copy {
                        Arrow::Copy { from: from_ep, to: dest_ep, row }
                    } else {
                        Arrow::Move { from: from_ep, to: dest_ep, row }
                    };
                    let edge = Some(MirEdge { from: call_at, to: target_bb.start_location() });
                    let mut rec = bctx.record(&arrow, None, edge, Some(if is_copy { "copy" } else { "move" }));
                    rec.at = Some(at);
                    rec.destination_place = Some(PlaceId::new(tcx, lhs));
                    rec.to_places = facts.drawn_column(&PlaceId::new(tcx, lhs)).map(|c| c.place.clone()).into_iter().collect();
                    rec.call = Some(callee.clone());
                    rec.from_call = Some(callee);
                    rec.from_protocol = proto;
                    rec.protocol = proto;
                    rec.place = extracted.map(|p| format!("{p:?}"));
                    rec.source_place = extracted.map(|p| bctx.source_place(p, at));
                    rec.projected = !origin.projection.is_empty();
                    rec.copy_value = Some(is_copy);
                    rec.value_type = Some(value_type);
                    // (A reference result says what it points to only
                    // through an exact callee summary.)
                    rec.provenance_known = !lhs.ty(body, tcx).ty.is_ref() || facts.call_relationships.call(call_at).is_some_and(|c|
                        c.return_lender.is_some() || c.return_sources.as_ref().is_some_and(|sources|
                            sources.len() == 1 && matches!(sources.first(), Some(crate::facts::call_relationships::ReturnSource::Input { within: false, .. }))));
                    // (The whole result, put in a temporary aggregate
                    // and taken out again, keeps its whole-result wording.)
                    rec.call_result = Some(origin).filter(|o| !o.projection.is_empty());
                    arrow_records.push(rec);
                    record_locs.push(Some(at));
                    arrows.push(arrow);
                }
            }
        }
        // T3: returns to the caller (`_0 = ...`) through reborrow
        // temporaries, aggregates, or exact callee summaries.
        if runs.contains(&block) && lhs.local == rustc_middle::mir::RETURN_PLACE && !return_is_unit {
            for origin in return_sources(tcx, body, facts, &flow, &assign.1, at) {
                let arrow = Arrow::Return { from: origin.from.clone(), row };
                let already = arrows.iter().any(|existing| *existing == arrow);
                if already {
                    // (The fact's own Return record may name no
                    // transported place; this operand's exact MIR type
                    // says whether the value is copied.)
                    for rec in arrow_records.iter_mut().filter(|r| r.arrow == arrow && r.value_type.is_none() && r.copy_value.is_none()) {
                        rec.value_type = origin.place.map(|p| crate::facts::semantics::ValueType::of(tcx, typing_env, p.ty(body, tcx).ty));
                        rec.copy_value = origin.copy_value;
                    }
                    continue;
                }
                let mut rec = bctx.record(&arrow, None, None, Some(origin.transfer));
                rec.at = Some(at);
                rec.place = origin.place.map(|p| format!("{p:?}"));
                rec.source_place = origin.place.map(|p| bctx.source_place(p, at));
                rec.from_columns = origin.place.map_or_else(Vec::new, |p| source_columns(tcx, facts, p));
                rec.from_places = origin.place.map_or_else(Vec::new, |p| source_column_places(tcx, facts, p));
                rec.place_label = origin.place_label;
                rec.place_words = origin.place_words;
                rec.payload_label = origin.place.and_then(|p| payload_phrase(tcx, body, facts, p));
                rec.projected = origin.projected;
                rec.via = origin.via;
                rec.copy_value = origin.copy_value;
                rec.value_type = origin.place.map(|p| crate::facts::semantics::ValueType::of(tcx, typing_env, p.ty(body, tcx).ty));
                arrow_records.push(rec);
                record_locs.push(Some(at));
                arrows.push(arrow);
            }
        }
        if found.is_empty() { continue; }
        let (hir, ancestors) = bctx.label_of(at);
        let index = ctx.records.len();
        ctx.records.push(EffectRec { kind: EffectKind::Init, places: found.iter().map(|(c, _)| c.clone()).collect(), loan: None });
        ctx.by_location.entry(at).or_default().push(index);
        for (place, kind) in found {
            push_effect(&mut effects, ModelEffect { place, kind, row, hir: hir.clone(), ancestors: ancestors.clone() });
        }
    }
}

/// Stage 6b: processes a MIR block's `TerminatorKind::Call` arguments, emitting
/// call-argument move, copy, borrow, and traced-projection arrows, and returns call
/// context for return-value tracing if the terminator is a resolved call.
fn scan_mir_block_call_args<'a, 'tcx>(
    bctx: &BuildCtx<'a, 'tcx>,
    st: &mut BuildState<'a, 'tcx>,
    block: rustc_middle::mir::BasicBlock,
    data: &'a rustc_middle::mir::BasicBlockData<'tcx>,
) -> Option<MirCallContext<'a, 'tcx>> {
    let tcx = bctx.tcx;
    let body = bctx.body;
    let facts = bctx.facts;
    let samples = &bctx.prep.samples[..];
    let flow = &bctx.prep.flow;
    let runs = &bctx.scan.runs;
    let typing_env = bctx.scan.typing_env;
    let body_id = &bctx.scan.body_id;
    let sample_of = &bctx.scan.sample_of;
    let arrows = &mut st.arrows;
    let arrow_records = &mut st.arrow_records;
    let record_locs = &mut st.record_locs;
    let ctx = &mut st.ctx;
    let mut effects = &mut st.effects;
    let at = body.terminator_loc(block);
    let TerminatorKind::Call { func, args, destination, fn_span, target, .. } = &data.terminator().kind else { return None };
    ctx.writes.entry(at).or_default().insert(destination.local);
    let Some(callee) = callee_name(tcx, func, *fn_span).or_else(|| {
        let operand = func.place()?;
        let traced = flow.value(operand, at)?;
        let crate::facts::flow::Origin::Place(place) = traced.origin else { return None };
        resolved_place_label(tcx, body, facts, place).map(|(name, _)| name)
    }) else { return None };
    let row = facts.call_relationships.call(at).map(|call| call.row)
        .or_else(|| sample_of.get(&SegmentPoint::After(at)).map(|found| samples[found[0]].row))
        .unwrap_or_else(|| tcx.row_of(body.source_info(at).span.source_callsite()).0);
    let (hir, ancestors) = bctx.label_of(at);
    let to = bctx.call_endpoint(at);
    // (A call that never runs, reached only through an imaginary
    // edge, moves nothing at runtime: no arrows for it.)
    let call_runs = runs.contains(&block);
    let protocol = occurrence_protocol(tcx, body, at);
    let macro_internal = fn_span.from_expansion() && !callee.ends_with('!');
    let macro_made = is_macro_expansion(*fn_span) && !callee.ends_with('!');
    // M0: the call's occurrence (its normal return edge) and slots.
    let call_occurrence = Occurrence { at, exit: None, successor: target.map(|t| t.start_location()) };
    let call_effect = |slot: EffectSlot, role: EffectKind| EffectId { body: body_id.clone(), occurrence: call_occurrence, slot, role };
    for (operand, arg) in args.iter().enumerate() {
      // Part of another call's result passed here (`consume(pair().count)`):
      // the producer's exact typed projection, from the value-flow service.
      if call_runs && !macro_internal {
        if let Some(traced) = arg.node.place().and_then(|p| traced_call(tcx, body, facts, &flow, p, at, None))
            .filter(|c| !c.origin.projection.is_empty() && !(c.from_expansion && !c.callee.ends_with('!')))
            // A reborrow of the whole returned reference is the
            // producer's result transfer below, not a second part
            // transfer. The shared tracer proves this by call identity.
            .filter(|c| !arg.node.place().is_some_and(|p|
                flow.flow.contains_result(p, at, c.at, flow.stop()).is_some())) {
            let value_type = crate::facts::semantics::ValueType::of(tcx, typing_env, arg.node.ty(body, tcx));
            let is_copy = value_type.copy;
            let from_traced = bctx.call_endpoint(traced.at);
            let arrow = if is_copy { Arrow::Copy { from: from_traced, to: to.clone(), row } }
                else { Arrow::Move { from: from_traced, to: to.clone(), row } };
            let edge = Some(MirEdge { from: traced.at, to: traced.target.start_location() });
            let mut rec = bctx.record(&arrow, None, edge, Some(if is_copy { "copy" } else { "move" }));
            rec.at = Some(at);
            rec.call = Some(callee.clone());
            rec.from_call = Some(traced.callee);
            rec.from_protocol = traced.protocol;
            rec.protocol = protocol;
            rec.consumer = Some(at);
            rec.consumer_id = crate::facts::call_relationships::CallId::at(body, at);
            rec.effect = Some(call_effect(EffectSlot::Operand(operand), if is_copy { EffectKind::Copy } else { EffectKind::Move }));
            rec.projected = true;
            rec.copy_value = Some(is_copy);
            rec.value_type = Some(value_type);
            rec.call_result = Some(traced.origin);
            // Preserve a method's adjusted receiver after a trait
            // deref. The deref's borrow is drawn on the guard, but
            // the final method receives this projected pointee.
            if operand == 0 && arg.node.ty(body, tcx).is_ref()
                && func.const_fn_def().is_some_and(|(def, _)|
                    matches!(tcx.def_kind(def), rustc_hir::def::DefKind::AssocFn)
                        && tcx.associated_item(def).is_method())
            {
                rec.place_words = arg.node.place().and_then(|p|
                    deref_projection_phrase(tcx, body, facts, &flow, tcx.mk_place_deref(p), at));
            }
            arrow_records.push(rec);
            record_locs.push(Some(at));
            arrows.push(arrow);
            continue;
        }
      }
      for (endpoint, name, how, alternative, origin, loan_at) in operand_names(tcx, body, facts, &flow, &arg.node, at) {
        // (bkfix 1: a reference a macro's expansion hands to its own
        // calls, `Argument::new_display(&*args.1)` for
        // `println!("{}", p.x(), p.y)`, refers to the place the macro
        // borrowed, `p.y`; MIR names it by the enclosing value, `p`,
        // whose own reference no argument is. Where that place's own
        // column has its hand-off to the call on the row, this one
        // is dropped below; a place with no hand-off of its own,
        // `self.data` through `self`, keeps it.)
        let alias = (fn_span.from_expansion() && callee.ends_with('!') && matches!(how, "Lend" | "LendMut"))
            .then(|| origin.and_then(|p| facts.column(&PlaceId::new(tcx, p))).filter(|c| endpoint.place() != Some(&c.place))
                .map(|c| c.place.clone())).flatten();
        // (The operand as MIR passes it: a temporary's defining
        // borrow or move names the projected place, `*b`, `v[_]`.)
        let passed = match &arg.node {
            rustc_middle::mir::Operand::Move(p) | rustc_middle::mir::Operand::Copy(p) => Some(*p),
            _ => None,
        };
        // Call-into-call arguments are emitted below from the producer
        // call via `value_flow.call_result_destinations` with exact
        // `from_call`, `from_protocol`, `edge` and producer `at`.
        let from_producer_call = passed.is_some_and(|p| p.projection.is_empty()
            && !facts.bindings.locals.contains_key(&p.local)
            && flow.value(p, at).is_some_and(|t| matches!(&t.origin,
                crate::facts::flow::Origin::CallResult { projection, .. } if projection.is_empty())));
        if !from_producer_call {
            let (arrow, kind) = match how {
                "Move" => (Arrow::Move { from: endpoint.clone(), to: to.clone(), row }, "Move"),
                "Copy" => (Arrow::Copy { from: endpoint.clone(), to: to.clone(), row }, "Copy"),
                "LendMut" => (Arrow::Borrow { lender: endpoint.clone(), holder: to.clone(), kind: "mut", row }, "Lend"),
                _ => (Arrow::Borrow { lender: endpoint.clone(), holder: to.clone(), kind: "shared", row }, "Lend"),
            };
            // (The temporary's reaching store, from the value-flow service.)
            // (Through a temporary's own borrow, `&b` of a reborrow of
            // `*b`: that borrow, `operand_names`.)
            let defining = loan_at.or_else(|| passed.filter(|p| p.projection.is_empty() && !facts.bindings.locals.contains_key(&p.local))
                .and_then(|p| flow.value(p, at)).and_then(|t| t.via.first().copied()))
                .filter(|l| l.statement_index < body[l.block].statements.len());
            let edge = target.map(|t| MirEdge { from: at, to: t.start_location() });
            // (Its loan: the borrow its reaching store makes.)
            let loans: BTreeSet<_> = defining.filter(|l| matches!(body[l.block].statements[l.statement_index].kind,
                StatementKind::Assign(ref a) if matches!(a.1, Rvalue::Ref(..)))).into_iter()
                .flat_map(|at| ctx.by_location.get(&at).into_iter().flatten())
                .map(|&i| &ctx.records[i]).filter(|r| r.kind == EffectKind::Borrow)
                .filter_map(|r| r.loan).collect();
            let loan = (loans.len() == 1).then(|| *loans.first().unwrap());
            let mut rec = bctx.record(&arrow, defining.or(Some(at)), edge, None);
            rec.loan = loan;
            rec.at = Some(at);
            rec.call = Some(callee.clone());
            rec.protocol = protocol;
            rec.consumer = Some(at);
            rec.consumer_id = crate::facts::call_relationships::CallId::at(body, at);
            rec.effect = Some(call_effect(EffectSlot::Operand(operand), match kind { "Move" => EffectKind::Move, "Copy" => EffectKind::Copy, _ => EffectKind::Borrow }));
            rec.alternative = alternative;
            if defining.is_none() {
                if let Some(p) = passed {
                    rec.place = Some(format!("{p:?}"));
                    rec.source_place = Some(bctx.source_place(p, at));
                    let resolved = resolved_place_label(tcx, body, facts, p);
                    rec.place_label = resolved.as_ref().map(|(l, _)| l.clone());
                    rec.place_words = record_place_phrase(tcx, body, facts, p);
                    rec.payload_label = payload_phrase(tcx, body, facts, p);
                    rec.projected = resolved.is_some_and(|(_, proj)| proj);
                    rec.value_type = Some(crate::facts::semantics::ValueType::of(tcx, typing_env, p.ty(body, tcx).ty));
                    rec.copy_value = rec.value_type.map(|t| t.copy);
                }
            }
            // (The source place the value-flow service found, `(o as
            // Some).0` read through a guard's reference, names it.)
            if let Some(p) = origin.filter(|p| !p.projection.is_empty() && defining.is_none()) {
                rec.place = Some(format!("{p:?}"));
                let resolved = resolved_place_label(tcx, body, facts, p);
                rec.place_label = resolved.as_ref().map(|(l, _)| l.clone());
                rec.place_words = record_place_phrase(tcx, body, facts, p);
                rec.projected = resolved.is_some_and(|(_, proj)| proj);
                rec.from_columns = source_columns(tcx, facts, p);
                rec.from_places = source_column_places(tcx, facts, p);
            }
            // (bkfix 1: the column of the place a macro's own call is
            // handed, `p.y`, `h7.r`.)
            rec.macro_alias = alias.clone();
            // (bkfix 15: the borrow a method's receiver passes, already
            // drawn where it is made, from its loan, `list.sort_by_key(|r| ..)`'s
            // `&mut list` on the call's first row: not again on the
            // row the call's terminator is filed on.)
            // (Only a method's receiver, the borrow its call makes of
            // `self`, by the callee's signature: a reference made in an
            // argument, `take(loop { break ra; })`, is drawn where the
            // call gets it.)
            let receiver = operand == 0 && func.const_fn_def().is_some_and(|(def, _)|
                matches!(tcx.def_kind(def), rustc_hir::def::DefKind::AssocFn) && tcx.associated_item(def).is_method());
            let issued: Vec<usize> = if receiver && matches!(arrow, Arrow::Borrow { .. }) { passed.map(|p| arrow_records.iter().enumerate().filter(|(_, r)| matches!((&r.arrow, &arrow),
                    (Arrow::Borrow { lender: l1, holder: h1, kind: k1, row: r1 }, Arrow::Borrow { lender: l2, holder: h2, kind: k2, row: r2 })
                        if l1 == l2 && h1 == h2 && k1 == k2 && r1 != r2)
                && r.loan.and_then(|l| facts.loans.iter().find(|i| i.loan == l)).and_then(|i| i.issue)
                    .is_some_and(|issue| flow.flow.carries(p, at, issue, crate::facts::flow::Stop::At(&flow.displayed))))
                .map(|(i, _)| i).collect()).unwrap_or_default() } else { Vec::new() };
            let drawn_at_issue = !issued.is_empty();
            // (lfS, D72.4: the issue row's ƒ then names the row the
            // call runs on, this terminator's.)
            if let (true, Arrow::Borrow { row: call_row, .. }) = (call_runs && !macro_made, &arrow) {
                for i in issued {
                    arrow_records[i].receiver_call_row = Some(*call_row);
                    arrow_records[i].receiver_call_at = Some(at);
                }
            }
            // (D13: a call a macro makes internally, `format_args!`'s
            // `Argument::new_display`, is not one the student wrote.)
            if call_runs && !macro_made && !drawn_at_issue {
                arrow_records.push(rec);
                record_locs.push(Some(at));
                arrows.push(arrow);
            }
            push_effect(&mut effects, ModelEffect { place: name, kind, row, hir: hir.clone(), ancestors: ancestors.clone() });
        } else {
            let kind = match how { "Move" => "Move", "Copy" => "Copy", _ => "Lend" };
            push_effect(&mut effects, ModelEffect { place: name, kind, row, hir: hir.clone(), ancestors: ancestors.clone() });
        }
      }
    }
    // T1: the value a returning call produces goes to its traced
    // destination(s): direct `let` init, reassignment (`s = f()`),
    // aggregate payload (`Some(f())`, `(f(), g())`), outer call
    // argument (`Box::new(f())`), or caller return (`return f()`).
    let ret_ty = destination.ty(body, tcx).ty;
    let unit_result = ret_ty.is_unit();
    let ret_copy = tcx.type_is_copy_modulo_regions(typing_env, tcx.erase_and_anonymize_regions(ret_ty));
    Some(MirCallContext {
        at,
        destination,
        args,
        fn_span: *fn_span,
        target,
        call_occurrence,
        callee,
        row,
        hir,
        ancestors,
        to,
        call_runs,
        protocol,
        macro_internal,
        ret_ty,
        unit_result,
        ret_copy,
    })
}

/// Stage 6c: traces the return value of a MIR call terminator to its destination
/// bindings, returns, or follow-on calls, and records the call's own endpoints.
fn scan_mir_block_call_return<'a, 'tcx>(
    bctx: &BuildCtx<'a, 'tcx>,
    st: &mut BuildState<'a, 'tcx>,
    call_ctx: MirCallContext<'_, 'tcx>,
) {
    let tcx = bctx.tcx;
    let body = bctx.body;
    let facts = bctx.facts;
    let flow = &bctx.prep.flow;
    let runs = &bctx.scan.runs;
    let typing_env = bctx.scan.typing_env;
    let return_is_unit = bctx.scan.return_is_unit;
    let body_id = &bctx.scan.body_id;
    let MirCallContext {
        at, destination, args, fn_span, target, call_occurrence, callee, row, hir, ancestors, to,
        call_runs, protocol, macro_internal, ret_ty, unit_result, ret_copy,
    } = call_ctx;
    let call_effect = |slot: EffectSlot, role: EffectKind| EffectId { body: body_id.clone(), occurrence: call_occurrence, slot, role };
    let arrows = &mut st.arrows;
    let arrow_records = &mut st.arrow_records;
    let record_locs = &mut st.record_locs;
    let mut effects = &mut st.effects;
    // _0 in a static initializer is the item's storage. It has no
    // caller to draw a return arrow to. V2 puts this receipt on the
    // declaration and keeps ordinary calls inside the initializer.
    let initializes_static = destination.local == rustc_middle::mir::RETURN_PLACE
        && matches!(tcx.def_kind(facts.def_id), rustc_hir::def::DefKind::Static { .. })
        && crate::text_oracle::v2::enabled();
    if call_runs && !unit_result && !macro_internal && !initializes_static {
        if let Some(next_bb) = *target {
            let edge = Some(MirEdge { from: at, to: next_bb.start_location() });
            // (D13: a closure call's result comes from the written call `f(x)`.)
            let callable = (protocol == Some("closure-call")).then(|| callable_column(tcx, body, facts, &flow, at)).flatten().map(|(n, p, _)| (n, p));
            // (lfQ, R7: a closure written where it is called, `(|| 7)()`:
            // no binding names it; its definition lies inside the call.)
            let inline_closure = protocol == Some("closure-call") && callable.is_none() && args.first().is_some_and(|a| matches!(
                a.node.ty(body, tcx).peel_refs().kind(), rustc_middle::ty::Closure(def, _) if fn_span.contains(tcx.def_span(*def))));
            let traced = facts.value_flow.call_result_destinations(at);
            if !traced.is_empty() {
                for dest in traced {
                    match dest {
                        crate::facts::value_flow::ResultDestination::Binding(local, path, store_at) => {
                            if destination.local != local && whole_result_reaches(body, &flow, at, store_at).is_none() {
                                continue;
                            }
                            // (A binding that takes a field of a temporary aggregate on a
                            // later row, `(None, n) => ..` of `match (w, make())`, receives
                            // it there, on that arm's path: T1d's arrow below.)
                            let from_aggregate_temp = body.basic_blocks[store_at.block].statements.get(store_at.statement_index)
                                .is_some_and(|st| bctx.line_of(st.source_info.span) != row && matches!(&st.kind, StatementKind::Assign(a) if matches!(&a.1,
                                    Rvalue::Use(rustc_middle::mir::Operand::Move(p) | rustc_middle::mir::Operand::Copy(p))
                                        if !p.projection.is_empty() && !facts.bindings.locals.contains_key(&p.local))));
                            if from_aggregate_temp { continue; }
                            // (A store of a part of this call's result is the
                            // extraction's own arrow, T1d's above.)
                            let extracted = body[store_at.block].statements.get(store_at.statement_index)
                                .and_then(|st| if let StatementKind::Assign(a) = &st.kind { Some(a) } else { None })
                                .and_then(|a| match &a.1 {
                                    Rvalue::Use(rustc_middle::mir::Operand::Move(p) | rustc_middle::mir::Operand::Copy(p)) if !p.projection.is_empty() => Some(*p),
                                    _ => None,
                                })
                                .and_then(|p| traced_call(tcx, body, facts, &flow, p, store_at, None));
                            if extracted.is_some_and(|c| c.at == at) { continue; }
                            let Some(dest_col_info) = facts.column(&return_path_place(local, &path)) else { continue };
                            let dest_col = dest_col_info.name.clone();
                            let result = Arrow::Move { from: to.clone(), to: Endpoint::Place(dest_col_info.place.clone()), row };
                            let mut rec = bctx.record(&result, None, edge.clone(), Some("move"));
                            rec.at = Some(at);
                            rec.call = Some(callee.clone());
                            rec.from_call = Some(callee.clone());
                            // Reference results can be projected/reborrowed on
                            // their way to the binding; don't describe those
                            // as receipt of the whole producer result.
                            if !ret_ty.is_ref() { rec.result_store = Some(store_at); }
                            rec.destination_stores = vec![store_at];
                            let target = return_path_place(local, &path);
                            rec.to_places = facts.drawn_column(&target).map(|c| c.place.clone()).into_iter().collect();
                            rec.destination_place = Some(target);
                            rec.call_result = Some(CallResultOrigin { at: at, row, place: PlaceId::new(tcx, *destination), projection: Vec::new(), borrow: None, part: None });
                            rec.provenance_known = !ret_ty.is_ref() || facts.call_relationships.call(at).is_some_and(|c|
                                c.return_lender.is_some() || c.return_sources.as_ref().is_some_and(|sources|
                                    sources.len() == 1 && matches!(sources.first(), Some(crate::facts::call_relationships::ReturnSource::Input { within: false, .. }))));
                            rec.effect = Some(call_effect(EffectSlot::Result, EffectKind::Init));
                            rec.from_protocol = protocol;
                            rec.protocol = protocol;
                            rec.place = Some(format!("{destination:?}"));
                            rec.place_label = resolved_place_label(tcx, body, facts, *destination).map(|(l, _)| l);
                            rec.place_words = record_place_phrase(tcx, body, facts, *destination);
                            rec.copy_value = Some(ret_copy);
                            rec.value_type = Some(crate::facts::semantics::ValueType::of(tcx, typing_env, ret_ty));
                            rec.destination_part = return_path_part_phrase(facts, local, &path);
                            rec.callable = callable.as_ref().map(|(name, _)| name.clone());
                            rec.inline_closure = inline_closure;
                            rec.callable_place = callable.as_ref().map(|(_, p)| p.clone());
                            rec.callable_local = callable.as_ref().map(|(_, p)| p.local);
                            arrow_records.push(rec);
                            record_locs.push(Some(at));
                            arrows.push(result);
                            push_effect(&mut effects, ModelEffect { place: dest_col, kind: "Init", row, hir: hir.clone(), ancestors: ancestors.clone() });
                        }
                        crate::facts::value_flow::ResultDestination::Argument(consumer_at, argument_index, field, _) => {
                            if !runs.contains(&consumer_at.block) { continue; }
                            let Some(wrapped) = whole_result_reaches(body, &flow, at, consumer_at) else { continue };
                            let TerminatorKind::Call { func: cfunc, fn_span: cspan, args: consumer_args, .. } = &body[consumer_at.block].terminator().kind else { continue };
                            let Some(consumer_callee) = callee_name(tcx, cfunc, *cspan) else { continue };
                            if cspan.from_expansion() && !consumer_callee.ends_with('!') { continue; }
                            let consumer_proto = occurrence_protocol(tcx, body, consumer_at);
                            let consumer_row = facts.call_relationships.call(consumer_at).map(|c| c.row).unwrap_or(row);
                            let result = Arrow::Move { from: to.clone(), to: bctx.call_endpoint(consumer_at), row: consumer_row };
                            let mut rec = bctx.record(&result, None, edge.clone(), Some(if ret_copy { "copy" } else { "move" }));
                            rec.at = Some(at);
                            // (A field of the aggregate passed: `Box::new(Cons(2, Box::new(Nil)))`.)
                            rec.destination_part = field.and_then(|_| consumer_args.get(argument_index))
                                .and_then(|a| aggregate_noun_phrase(tcx, a.node.ty(body, tcx)))
                                .map(|noun| noun.with_plain(" passed to ").with_code(consumer_callee.clone()));
                            rec.callable = callable.as_ref().map(|(name, _)| name.clone());
                            rec.inline_closure = inline_closure;
                            rec.callable_place = callable.as_ref().map(|(_, p)| p.clone());
                            rec.callable_local = callable.as_ref().map(|(_, p)| p.local);
                            rec.call = Some(consumer_callee);
                            rec.consumer = Some(consumer_at);
                            rec.consumer_id = crate::facts::call_relationships::CallId::at(body, consumer_at);
                            if !wrapped.path.is_empty() {
                                let TerminatorKind::Call { args: cargs, .. } = &body[consumer_at.block].terminator().kind else { continue };
                                // (The new value the operand is: a variant's
                                // or a struct's name, a tuple, an array.)
                                rec.wrapped_in = cargs.iter().filter_map(|a| a.node.place())
                                    .find(|p| flow.flow.contains_result(*p, consumer_at, at, flow.stop()).is_some())
                                    .and_then(|p| flow.value(p, consumer_at))
                                    .and_then(|t| match t.origin { crate::facts::flow::Origin::New { at: built, .. } => Some(built), _ => None })
                                    .and_then(|built| match body[built.block].statements.get(built.statement_index).map(|st| &st.kind) {
                                        Some(StatementKind::Assign(a)) => match &a.1 {
                                            Rvalue::Aggregate(kind, _) => Some(match **kind {
                                                rustc_middle::mir::AggregateKind::Adt(def, variant, ..) => {
                                                    let adt = tcx.adt_def(def);
                                                    if adt.is_enum() { adt.variant(variant).name.to_string() } else { tcx.item_name(def).to_string() }
                                                }
                                                rustc_middle::mir::AggregateKind::Tuple => "tuple".to_owned(),
                                                rustc_middle::mir::AggregateKind::Array(_) => "array".to_owned(),
                                                _ => "value".to_owned(),
                                            }),
                                            _ => None,
                                        },
                                        _ => None,
                                    });
                            }
                            rec.from_call = Some(callee.clone());
                            // The producer owns this transfer, including
                            // a reborrow of its returned reference. Keep
                            // the consumer's exact reference description
                            // when merging the two records into one arrow.
                            let reference_origin = if wrapped.path.is_empty() {
                                let TerminatorKind::Call { args: cargs, .. } = &body[consumer_at.block].terminator().kind else { continue };
                                cargs.iter().filter_map(|a| a.node.place())
                                    .filter(|p| flow.flow.contains_result(*p, consumer_at, at, flow.stop()).is_some_and(|c| c.path.is_empty()))
                                    .filter_map(|p| traced_call(tcx, body, facts, &flow, p, consumer_at, None))
                                    .find(|c| c.at == at && !c.origin.projection.is_empty())
                                    .map(|c| c.origin)
                            } else { None };
                            rec.call_result = Some(reference_origin.unwrap_or(CallResultOrigin {
                                at: at, row, place: PlaceId::new(tcx, *destination), projection: Vec::new(), borrow: None, part: None }));
                            rec.provenance_known = !ret_ty.is_ref() || facts.call_relationships.call(at).is_some_and(|c|
                                c.return_lender.is_some() || c.return_sources.as_ref().is_some_and(|sources|
                                    sources.len() == 1 && matches!(sources.first(), Some(crate::facts::call_relationships::ReturnSource::Input { within: false, .. }))));

                            rec.effect = Some(call_effect(EffectSlot::Result, EffectKind::Init));
                            rec.from_protocol = protocol;
                            rec.protocol = consumer_proto;
                            rec.place = Some(format!("{destination:?}"));
                            rec.copy_value = Some(ret_copy);
                            rec.value_type = Some(crate::facts::semantics::ValueType::of(tcx, typing_env, ret_ty));
                            arrow_records.push(rec);
                            record_locs.push(Some(at));
                            arrows.push(result);
                        }
                        crate::facts::value_flow::ResultDestination::Return(path, _) => {
                            if return_is_unit { continue; }
                            if destination.local != rustc_middle::mir::RETURN_PLACE
                                && !whole_result_returned(body, &flow, at)
                            {
                                continue;
                            }
                            // A direct return assignment carries its exact
                            // projection/reborrow above. Do not describe that
                            // same transfer again as the whole call result.
                            if path.is_empty() && body.basic_blocks.iter_enumerated().any(|(bb, data)|
                                runs.contains(&bb) && data.statements.iter().enumerate().any(|(i, st)| {
                                    let StatementKind::Assign(a) = &st.kind else { return false };
                                    let there = rustc_middle::mir::Location { block: bb, statement_index: i };
                                    a.0.local == rustc_middle::mir::RETURN_PLACE && match &a.1 {
                                        Rvalue::Use(rustc_middle::mir::Operand::Move(p) | rustc_middle::mir::Operand::Copy(p)) if !p.projection.is_empty() =>
                                            traced_call(tcx, body, facts, &flow, *p, there, None).is_some_and(|c| c.at == at),
                                        _ => false,
                                    }
                                })) { continue; }
                            let result = Arrow::Return { from: to.clone(), row };
                            let mut rec = bctx.record(&result, None, edge.clone(), Some("return"));
                            rec.at = Some(at);
                            rec.callable = callable.as_ref().map(|(name, _)| name.clone());
                            rec.inline_closure = inline_closure;
                            rec.callable_place = callable.as_ref().map(|(_, p)| p.clone());
                            rec.callable_local = callable.as_ref().map(|(_, p)| p.local);
                            rec.call = Some(callee.clone());
                            rec.from_call = Some(callee.clone());
                            rec.call_result = Some(CallResultOrigin { at: at, row, place: PlaceId::new(tcx, *destination), projection: Vec::new(), borrow: None, part: None });
                            rec.provenance_known = !ret_ty.is_ref() || facts.call_relationships.call(at).is_some_and(|c|
                                c.return_lender.is_some() || c.return_sources.as_ref().is_some_and(|sources|
                                    sources.len() == 1 && matches!(sources.first(), Some(crate::facts::call_relationships::ReturnSource::Input { within: false, .. }))));
                            rec.effect = Some(call_effect(EffectSlot::Result, EffectKind::Init));
                            rec.from_protocol = protocol;
                            rec.protocol = protocol;
                            rec.place = Some(format!("{destination:?}"));
                            rec.copy_value = Some(ret_copy);
                            rec.value_type = Some(crate::facts::semantics::ValueType::of(tcx, typing_env, ret_ty));
                            arrow_records.push(rec);
                            record_locs.push(Some(at));
                            arrows.push(result);
                        }
                    }
                }
            } else {
                let dest = if destination.local == rustc_middle::mir::RETURN_PLACE { Some((Endpoint::Caller, "the caller".to_owned())) }
                    else if destination.projection.is_empty() { facts.bindings.locals.get(&destination.local).map(|n| (Endpoint::Place(PlaceId::local(destination.local)), n.clone())) } else { None };
                if let Some((dest_ep, dest)) = dest {
                    let result = if dest_ep.is_caller() {
                        Arrow::Return { from: to.clone(), row }
                    } else {
                        Arrow::Move { from: to.clone(), to: dest_ep, row }
                    };
                    let mut rec = bctx.record(&result, None, edge, Some(if destination.local == rustc_middle::mir::RETURN_PLACE { "return" } else { "move" }));
                    rec.at = Some(at);
                    rec.call = Some(callee.clone());
                    rec.from_call = Some(callee.clone());
                            rec.call_result = Some(CallResultOrigin { at: at, row, place: PlaceId::new(tcx, *destination), projection: Vec::new(), borrow: None, part: None });
                            rec.provenance_known = !ret_ty.is_ref() || facts.call_relationships.call(at).is_some_and(|c|
                                c.return_lender.is_some() || c.return_sources.as_ref().is_some_and(|sources|
                                    sources.len() == 1 && matches!(sources.first(), Some(crate::facts::call_relationships::ReturnSource::Input { within: false, .. }))));
                            rec.effect = Some(call_effect(EffectSlot::Result, EffectKind::Init));
                    rec.from_protocol = protocol;
                    rec.protocol = protocol;
                    rec.place = Some(format!("{destination:?}"));
                    rec.place_label = resolved_place_label(tcx, body, facts, *destination).map(|(l, _)| l);
                    rec.place_words = record_place_phrase(tcx, body, facts, *destination);
                    rec.copy_value = Some(ret_copy);
                            rec.value_type = Some(crate::facts::semantics::ValueType::of(tcx, typing_env, ret_ty));
                    arrow_records.push(rec);
                    record_locs.push(Some(at));
                    arrows.push(result);
                    push_effect(&mut effects, ModelEffect { place: dest, kind: "Init", row, hir: hir.clone(), ancestors: ancestors.clone() });
                }
            }
        }
    }
    // The call's own endpoint: the function the value comes from or goes to.
    push_effect(&mut effects, ModelEffect { place: callee.clone(), kind: "Move", row, hir: hir.clone(), ancestors: ancestors.clone() });
    push_effect(&mut effects, ModelEffect { place: callee, kind: "Init", row, hir, ancestors });
}

/// Stage 7a: emits loan-carrying arrows for loans transferred through call results or
/// stored into mutable receivers (`facts.call_relationships`), returning the set of
/// `(holder_place, loan)` slots already handled so Stage 7b avoids duplicates.
fn collect_call_result_loan_transfers<'a, 'tcx>(
    bctx: &BuildCtx<'a, 'tcx>,
    st: &mut BuildState<'a, 'tcx>,
) -> (BTreeSet<(PlaceId, usize)>, BTreeSet<(usize, PlaceId)>) {
    let tcx = bctx.tcx;
    let body = bctx.body;
    let bwf = bctx.bwf;
    let facts = bctx.facts;
    let flow = &bctx.prep.flow;
    let runs = &bctx.scan.runs;
    let arrows = &mut st.arrows;
    let arrow_records = &mut st.arrow_records;
    let record_locs = &mut st.record_locs;
    let loan_lender = |info: &LoanInfo| -> (Option<PlaceId>, Option<Place<'tcx>>) {
        let place = borrowed_place(tcx, body, bwf, info);
        let col = place.and_then(|p| facts.column(&PlaceId::new(tcx, p)).map(|c| c.place.clone()))
            .or_else(|| info.lender_local.filter(|l| facts.bindings.locals.contains_key(l)).map(PlaceId::local));
        (col, place)
    };
    let mut result_slots: BTreeSet<(PlaceId, usize)> = BTreeSet::new();
    // A receiver's region can contain loans from mutually exclusive
    // argument branches. Keep restrictions in the facts, but do not
    // claim both references were stored in the receiver.
    let conditional_stores: BTreeSet<(usize, PlaceId)> = facts.call_relationships.calls.iter()
        .filter_map(|call| call.holders.as_ref()?.receiver.as_ref())
        .flat_map(|recv| recv.operands.iter().filter(|op| op.conditional)
            .map(|op| (op.loan, recv.place.id()))).collect();
    // A call that writes through a reference variable it is passed
    // (`read_slot(slot, ..)`, `self.push(a)` with `self: &mut Vec<_>`)
    // stores the loan in what the reference points to, not in the
    // reference itself: the holder is `*slot`, `*self`.
    let is_stored_through = |call_loc: rustc_middle::mir::Location, col: &PlaceId| -> bool {
        facts.columns.iter().find(|c| c.place == *col && c.kind == ColumnKind::Var).is_some_and(|c| {
            let TerminatorKind::Call { args, .. } = &body[call_loc.block].terminator().kind else { return false };
            args.iter().filter_map(|a| a.node.place()).filter_map(|p| argument_referent(tcx, body, &flow, p, call_loc))
                .any(|r| r.local == c.local && r.projection.as_slice() == [ProjectionElem::Deref])
        })
    };
    let stored_through = |call_loc, col: &PlaceId| -> Endpoint {
        if is_stored_through(call_loc, col) {
            let mut p = col.clone();
            p.projection.push(EndProjection::Deref);
            Endpoint::Place(p)
        } else {
            Endpoint::Place(col.clone())
        }
    };
    let same_holder = |holder: &Endpoint, target: &PlaceId| -> bool {
        holder.place() == Some(target) || holder.deref_base().as_ref() == Some(target)
    };
    // A mutable argument can retain the loan without returning a
    // value (`keep(&mut container, reference)`). Preserve the
    // existing store relation; unknown return provenance applies
    // to result holders, not to this argument's storage.
    let _is_argument_storage = |call_loc: rustc_middle::mir::Location, col: &PlaceId| -> bool {
        facts.columns.iter().find(|c| c.place == *col).is_some_and(|c| {
            let TerminatorKind::Call { args, .. } = &body[call_loc.block].terminator().kind else { return false };
            args.iter().filter_map(|a| a.node.place())
                .filter(|p| p.ty(body, tcx).ty.ref_mutability().is_some_and(|m| m.is_mut()))
                .filter_map(|p| argument_referent(tcx, body, &flow, p, call_loc))
                .any(|p| p.local == c.local)
        })
    };
    // An item an iterator yields from a call with unknown item
    // provenance (`IteratorStorage::opaque_item_loans`: a custom
    // `DerefMut`, a function returning fresh storage) is restricted
    // by the loan's lifetime but not known to point into the lender.
    let opaque_item = |loan: usize, holder_col: &PlaceId| facts.iterators.iter().any(|it| it.opaque_item_loans.contains(&loan)
        && facts.columns.iter().find(|c| c.place == *holder_col).is_some_and(|c| it.bindings.iter().any(|b| b.local == c.local)));
    // Pass 4A: `call_relationships.calls` -> `holders.result` and `holders.receiver`.
    for call in &facts.call_relationships.calls {
        if !call.can_return || !runs.contains(&call.location.block) { continue; }
        let TerminatorKind::Call { func, args, fn_span, target: Some(next_bb), .. } = &body[call.location.block].terminator().kind else { continue };
        if fn_span.from_expansion() { continue; }
        let proto = call_protocol(tcx, func);
        if matches!(proto, Some("for-loop" | "try" | "closure-call")) { continue; }
        let callee = callee_name(tcx, func, *fn_span);
        let edge = Some(MirEdge { from: call.location, to: next_bb.start_location() });
        let Some(holders) = call.holders.as_ref() else { continue };
        if let Some(result) = holders.result.as_ref() {
            let carried: BTreeSet<usize> = result.slots.iter()
                .flat_map(|s| s.loans.intersection(&result.argument_loans).copied()).collect();
            let superseded: BTreeSet<usize> = carried.iter().filter_map(|&l| facts.loans.iter().find(|i| i.loan == l))
                .flat_map(|i| i.made_through.iter().copied()).filter(|l0| carried.contains(l0)).collect();
            for slot in &result.slots {
                let slot_id = slot.place.id();
                if !facts.columns.iter().any(|c| c.place == slot_id) { continue; }
                result_slots.insert((slot_id.clone(), call.row));
                let referent = slot_referent(tcx, body, &flow, call.location, func, args, result, slot, call.return_sources.as_ref());
                let provenance_known = referent.is_some();
                // (D34: a loan of static data, a literal's `*text`,
                // restricts nothing: no lender to name.)
                let candidates: Vec<_> = slot.loans.intersection(&result.argument_loans)
                    .filter(|id| !superseded.contains(id) && !static_loan(facts, **id, 0)).collect();
                // R6 (lfP): a loan made on the call's row that reaches
                // the call inside a closure argument, `wrap(&a, || &mut
                // b)`, `keep(|| &mut slot)`. The result is tied to it
                // by the signature: the facts can't say which
                // reference it holds, but the loan is kept live while
                // the result is in use. Such a call still gets an
                // arrow per loan made on its row: a definite one where
                // a payload of the callee's body is that argument's
                // reference, else the lifetime-constraint hedge. A
                // loan made before the call (`x`'s, inside `slot`)
                // reaches the result only from inside an argument's
                // value; its lender's stroke states that, not an arrow.
                let closure_carried = |info: &LoanInfo| -> bool {
                    let Some(issue) = info.issue else { return false };
                    info.line == call.row && args.iter().filter_map(|a| a.node.place())
                        .filter(|p| p.ty(body, tcx).ty.is_closure())
                        .any(|p| flow.flow.carries(p, call.location, issue, crate::facts::flow::Stop::At(&flow.displayed)))
                };
                let direct_loan = |info: &LoanInfo| loan_argument_referent(tcx, body, &flow, call.location, info)
                    .is_some_and(|p| Some(p.local) == info.lender_local);
                let closure_mixed = candidates.len() > 1 && referent.is_none() && candidates.iter().any(|&&id|
                    facts.loans.iter().find(|i| i.loan == id).is_some_and(|i| !direct_loan(i) && closure_carried(i)));
                // (The loan whose argument a payload of the callee's
                // body returns, always: `Some((x, f()))`'s field 0.)
                let payload_proves = |info: &LoanInfo| call.return_payloads.iter().any(|p| p.always_present()
                    && p.sources.len() == 1
                    && p.lender.as_ref().is_some_and(|l| Some(Local::from_usize(l.local)) == info.lender_local))
                    && direct_loan(info);
                // More than one region loan is a restriction, not a
                // field-origin proof: no one of them is the result's
                // referent. G5: each is drawn as a lender the result
                // can refer to, never as the one it does.
                let tied: Vec<String> = if closure_mixed { Vec::new() } else if candidates.len() > 1 && referent.is_none() {
                    let roots: Option<BTreeSet<_>> = candidates.iter().map(|&&id|
                        facts.loans.iter().find(|info| info.loan == id)?.lender_local).collect();
                    // (Only loans the call's own arguments carry, each a
                    // reference into its lender: `longest(&a, &b)`. A loan
                    // the result carries from inside an argument's value,
                    // `a1` in `refs.iter()`, is not one it can refer to.)
                    let direct = candidates.iter().all(|&&id| facts.loans.iter().find(|info| info.loan == id)
                        .is_some_and(|info| loan_argument_referent(tcx, body, &flow, call.location, info)
                            .is_some_and(|p| Some(p.local) == info.lender_local)));
                    if roots.is_some_and(|roots| roots.len() == 1) { Vec::new() } else if !direct { continue } else {
                        let mut lenders: Vec<String> = candidates.iter().filter_map(|&&id| facts.loans.iter()
                            .find(|i| i.loan == id && i.runs && matches!(i.source, LoanSource::Borrow | LoanSource::Untracked)))
                            .filter_map(|info| loan_lender(info).0.and_then(|p| facts.column(&p)).map(|c| c.name.clone())).collect();
                        lenders.sort();
                        lenders.dedup();
                        // (A lender this can't name: say nothing of any.)
                        if lenders.len() < 2 { continue; }
                        lenders
                    }
                } else { Vec::new() };

                for &loan_id in slot.loans.intersection(&result.argument_loans) {
                    if superseded.contains(&loan_id) || static_loan(facts, loan_id, 0) { continue; }
                    let has_child = result.slots.iter().any(|other| {
                        let oid = other.place.id();
                        oid != slot_id && slot_id.contains(&oid)
                            && other.loans.contains(&loan_id)
                            && facts.columns.iter().any(|c| c.place == oid)
                    });
                    if has_child { continue; }
                    let Some(info) = facts.loans.iter().find(|i| i.loan == loan_id && i.runs && matches!(i.source, LoanSource::Borrow | LoanSource::Untracked)) else { continue };
                    if closure_mixed && info.line != call.row { continue; }
                    let (Some(lender_col), original_place) = loan_lender(info) else { continue };
                    let referent = referent.or_else(|| loan_argument_referent(tcx, body, &flow, call.location, info));
                    // (Through an earlier call's result a compiler
                    // temporary holds, `map.entry(word).or_insert(0)`:
                    // the temporary lends nothing; the one loan the
                    // result carries is borrowck's, of its lender.)
                    let through_temporary = referent.is_some_and(|p| Some(p.local) != info.lender_local
                        && !body.local_decls[p.local].is_user_variable()) && candidates.len() == 1;
                    let referent = referent.filter(|_| !through_temporary);
                    if let Some(p) = referent {
                        if Some(p.local) != info.lender_local { continue; }
                        // Different fields of one local must not be cross-paired.
                        if original_place.is_some_and(|q| q.local == p.local
                            && !p.projection.starts_with(q.projection.as_slice())
                            && !q.projection.starts_with(p.projection.as_slice())) { continue; }
                    }
                    let lender_place = referent.or(original_place);
                    if lender_col == slot_id || opaque_item(loan_id, &slot_id) { continue; }
                    let lender_ep = Endpoint::Place(lender_col.clone());
                    let holder_ep = Endpoint::Place(slot_id.clone());
                    let arrow = Arrow::Borrow { lender: lender_ep.clone(), holder: holder_ep.clone(), kind: info.kind.as_str(), row: call.row };
                    if arrows.iter().any(|a| matches!(a, Arrow::Borrow { lender, holder, row, kind }
                        if lender == &lender_ep && holder == &holder_ep && *row == call.row && *kind == info.kind.as_str())) { continue; }
                    let mut rec = bctx.record(&arrow, None, edge.clone(), Some(if info.kind == FactBorrowKind::Mut { "mut" } else { "shared" }));
                    rec.at = Some(call.location);
                    rec.call = callee.clone();
                    rec.protocol = occurrence_protocol(tcx, body, call.location);
                    rec.via = callee.clone();
                    rec.unwrap_reference = unwrap_reference(tcx, body, call.location);
                    rec.takes_option = args
                        .first()
                        .and_then(|a| a.node.ty(body, tcx).ty_adt_def())
                        .is_some_and(|adt| {
                            tcx.is_diagnostic_item(rustc_span::sym::Option, adt.did())
                        });
                    rec.provenance_known =
                        provenance_known || closure_mixed && payload_proves(info);
                    rec.tied_lenders = tied.clone();
                    rec.loan = Some(loan_id);
                    rec.destination_place = Some(slot_id.clone());
                    rec.to_places = facts.column(&slot_id).map(|c| c.place.clone()).into_iter().collect();
                    rec.place = lender_place.map(|p| format!("{p:?}"));
                    rec.source_place = lender_place.map(|p| bctx.source_place(p, call.location));
                    let resolved = lender_place.and_then(|p| resolved_place_label(tcx, body, facts, p));
                    rec.place_label = resolved.as_ref().map(|(l, _)| l.clone());
                    rec.place_words = lender_place.and_then(|p| record_place_phrase(tcx, body, facts, p));
                    rec.projected = resolved.is_some_and(|(_, proj)| proj);
                    arrow_records.push(rec);
                    record_locs.push(Some(call.location));
                    arrows.push(arrow);
                }
            }
        }
        if let Some(recv) = holders.receiver.as_ref() {
            let recv_id = recv.place.id();
            if !recv.unchanged && facts.columns.iter().any(|c| c.place == recv_id) {
                for rl in &recv.loans {
                    if !rl.newly_held || conditional_stores.contains(&(rl.loan, recv_id.clone())) { continue; }
                    let Some(info) = facts.loans.iter().find(|i| i.loan == rl.loan && i.runs
                        && matches!(i.source, LoanSource::Borrow | LoanSource::Untracked) && i.line == call.row) else { continue };
                    let (Some(lender_col), lender_place) = loan_lender(info) else { continue };
                    if lender_col == recv_id { continue; }
                    let lender_ep = Endpoint::Place(lender_col.clone());
                    let holder_ep = stored_through(call.location, &recv_id);
                    let arrow = Arrow::Borrow { lender: lender_ep.clone(), holder: holder_ep, kind: info.kind.as_str(), row: call.row };
                    if arrows.iter().any(|a| matches!(a, Arrow::Borrow { lender, holder, row, kind }
                        if lender == &lender_ep && same_holder(holder, &recv_id) && *row == call.row && *kind == info.kind.as_str())) { continue; }
                    let mut rec = bctx.record(&arrow, None, edge.clone(), Some(if info.kind == FactBorrowKind::Mut { "mut" } else { "shared" }));
                    rec.at = Some(call.location);
                    rec.call = callee.clone();
                    rec.protocol = occurrence_protocol(tcx, body, call.location);
                    rec.via = callee.clone();
                    // (lfQ, 1888: a mutable loan the receiver keeps
                    // through a shared reference: every non-receiver
                    // argument that carries it is a `&T`.)
                    // (agg5, 1732: also a shared borrow of a reference
                    // binding itself, `&q` with `q: &String`, that the
                    // call's result keeps in the receiver,
                    // `nested.push(pick(&mut p, &q, f))`.)
                    rec.stored_by = callee.clone();
                    let binding_lender = lender_place.is_some_and(|p| p.projection.is_empty() && p.ty(body, tcx).ty.is_ref());
                    if info.kind == FactBorrowKind::Mut || binding_lender {
                        // (By value flow; where it can't follow the loan,
                        // through another call's result, every argument
                        // that can hold a reference.)
                        let inputs: Vec<_> = args.iter().skip(1).filter_map(|a| a.node.place()).collect();
                        let traced: Vec<_> = inputs.iter().copied()
                            .filter(|p| info.issue.is_some_and(|issue| flow.flow.carries(*p, call.location, issue, crate::facts::flow::Stop::At(&flow.displayed))))
                            .collect();
                        let carriers = if traced.is_empty() {
                            inputs.into_iter().filter(|p| p.ty(body, tcx).ty.walk().any(|g| g.as_region().is_some())).collect()
                        } else { traced };
                        let shared = !carriers.is_empty() && carriers.iter()
                            .all(|p| p.ty(body, tcx).ty.ref_mutability() == Some(rustc_middle::mir::Mutability::Not));
                        rec.stored_shared = shared.then(|| lender_place.is_some_and(|p| p.projection.is_empty() && p.ty(body, tcx).ty.is_ref()));
                    }
                    rec.loan = Some(rl.loan);
                    rec.destination_place = Some(recv_id.clone());
                    rec.to_places = facts.column(&recv_id).map(|c| c.place.clone()).into_iter().collect();
                    rec.place = lender_place.map(|p| format!("{p:?}"));
                    rec.source_place = lender_place.map(|p| bctx.source_place(p, call.location));
                    let resolved = lender_place.and_then(|p| resolved_place_label(tcx, body, facts, p));
                    rec.place_label = resolved.as_ref().map(|(l, _)| l.clone());
                    rec.place_words = lender_place.and_then(|p| record_place_phrase(tcx, body, facts, p));
                    rec.projected = resolved.is_some_and(|(_, proj)| proj);
                    arrow_records.push(rec);
                    record_locs.push(Some(call.location));
                    arrows.push(arrow);
                }
            }
        }
    }
    (result_slots, conditional_stores)
}

/// Stage 7b: emits loan-carrying arrows for `via_call` loans in `facts.loans` not
/// already covered by `call_relationships` in Stage 7a.
fn collect_orphan_loan_transfers<'a, 'tcx>(
    bctx: &BuildCtx<'a, 'tcx>,
    st: &mut BuildState<'a, 'tcx>,
    result_slots: &BTreeSet<(PlaceId, usize)>,
    conditional_stores: &BTreeSet<(usize, PlaceId)>,
) {
    let tcx = bctx.tcx;
    let body = bctx.body;
    let bwf = bctx.bwf;
    let facts = bctx.facts;
    let flow = &bctx.prep.flow;
    let runs = &bctx.scan.runs;
    let tied_only = &mut st.tied_only;
    let arrows = &mut st.arrows;
    let arrow_records = &mut st.arrow_records;
    let record_locs = &mut st.record_locs;
    let is_stored_through = |call_loc: rustc_middle::mir::Location, col: &PlaceId| -> bool {
        facts.columns.iter().find(|c| c.place == *col && c.kind == ColumnKind::Var).is_some_and(|c| {
            let TerminatorKind::Call { args, .. } = &body[call_loc.block].terminator().kind else { return false };
            args.iter().filter_map(|a| a.node.place()).filter_map(|p| argument_referent(tcx, body, &flow, p, call_loc))
                .any(|r| r.local == c.local && r.projection.as_slice() == [ProjectionElem::Deref])
        })
    };
    let stored_through = |call_loc, col: &PlaceId| -> Endpoint {
        if is_stored_through(call_loc, col) {
            let mut p = col.clone();
            p.projection.push(EndProjection::Deref);
            Endpoint::Place(p)
        } else {
            Endpoint::Place(col.clone())
        }
    };
    let same_holder = |holder: &Endpoint, target: &PlaceId| -> bool {
        holder.place() == Some(target) || holder.deref_base().as_ref() == Some(target)
    };
    let is_argument_storage = |call_loc: rustc_middle::mir::Location, col: &PlaceId| -> bool {
        facts.columns.iter().find(|c| c.place == *col).is_some_and(|c| {
            let TerminatorKind::Call { args, .. } = &body[call_loc.block].terminator().kind else { return false };
            args.iter().filter_map(|a| a.node.place())
                .filter(|p| p.ty(body, tcx).ty.ref_mutability().is_some_and(|m| m.is_mut()))
                .filter_map(|p| argument_referent(tcx, body, &flow, p, call_loc))
                .any(|p| p.local == c.local)
        })
    };
    let opaque_item = |loan: usize, holder_col: &PlaceId| facts.iterators.iter().any(|it| it.opaque_item_loans.contains(&loan)
        && facts.columns.iter().find(|c| c.place == *holder_col).is_some_and(|c| it.bindings.iter().any(|b| b.local == c.local)));
    let loan_lender = |info: &LoanInfo| -> (Option<PlaceId>, Option<Place<'tcx>>) {
        let place = borrowed_place(tcx, body, bwf, info);
        let col = place.and_then(|p| facts.column(&PlaceId::new(tcx, p)).map(|c| c.place.clone()))
            .or_else(|| info.lender_local.filter(|l| facts.bindings.locals.contains_key(l)).map(PlaceId::local));
        (col, place)
    };
    // Pass 4B: `facts.loans` with `via_call` not already covered by
    // `call_relationships` (e.g. `let t: &str = s.as_str()` where `t`
    // reborrows the call temp, or `let first = &people[0].name`).
    for info in &facts.loans {
        if !info.runs || !matches!(info.source, LoanSource::Borrow | LoanSource::Untracked) || info.via_call.is_empty() || info.in_macro.is_some() {
            continue;
        }
        let (Some(lender_col), lender_place) = loan_lender(info) else { continue };
        let row_data = facts.rows.iter().find(|r| r.line == info.line);
        // Calls on this row (excluding D13 protocols).
        let row_calls: Vec<_> = facts.call_relationships.calls.iter()
            .filter(|c| c.row == info.line && c.can_return && runs.contains(&c.location.block))
            .filter_map(|c| {
                let TerminatorKind::Call { func, fn_span, .. } = &body[c.location.block].terminator().kind else { return None };
                if fn_span.from_expansion() { return None; }
                let proto = call_protocol(tcx, func);
                let name = callee_name(tcx, func, *fn_span)?;
                Some((c, name, proto))
            }).collect();
        if !row_calls.is_empty() && row_calls.iter().all(|(_, _, p)| matches!(p, Some("for-loop" | "try" | "closure-call"))) {
            continue;
        }
        // Resolve `via` strictly from MIR: follow the loan's issue
        // assignment forward through single-use temporaries/reborrows
        // to the exact `Call` that consumes this loan (never guess
        // from another call on the same line, e.g. `a.iter_mut().zip(b.iter())`).
        let call_takes_loan = |call_loc: rustc_middle::mir::Location| -> bool {
            let call_rel = facts.call_relationships.call(call_loc);
            if call_rel.and_then(|c| c.return_lender.as_ref())
                .is_some_and(|rl| Some(Local::from_usize(rl.local)) == info.lender_local)
            {
                return true;
            }
            if call_rel.and_then(|c| c.holders.as_ref()).is_some_and(|h| {
                h.result.as_ref().is_some_and(|r| r.argument_loans.contains(&info.loan))
                    || h.receiver.as_ref().is_some_and(|r| r.loans.iter().any(|l| l.loan == info.loan))
            }) {
                return true;
            }
            let Some(issue) = info.issue else { return false };
            let Some(StatementKind::Assign(asg)) = body.basic_blocks.get(issue.block)
                .and_then(|d| d.statements.get(issue.statement_index)).map(|s| &s.kind) else { return false };
            // (The value-flow service follows the issued reference
            // through temporaries, reborrows and deref/index calls to
            // the call's operands; its own holder is followed too.)
            let mut stop = flow.displayed.clone();
            stop.remove(&asg.0.local);
            let TerminatorKind::Call { args, .. } = &body[call_loc.block].terminator().kind else { return false };
            args.iter().filter_map(|a| a.node.place())
                .any(|p| flow.flow.carries(p, call_loc, issue, crate::facts::flow::Stop::At(&stop)))
        };
        let via_call = row_calls.iter()
            .find(|(c, _, p)| !matches!(p, Some("deref" | "index" | "for-loop" | "try" | "closure-call")) && call_takes_loan(c.location));
        let via_name = via_call.map(|(_, name, _)| name.clone());
        let lender_place = via_call.and_then(|(call, _, _)|
            loan_argument_referent(tcx, body, &flow, call.location, info)).or(lender_place);
        for holder_place in &info.via_call {
            let Some(holder_column) = facts.column(holder_place) else { continue };
            let holder_id = holder_column.place.clone();
            let holder_col = holder_column.name.clone();
            let holder_name = &holder_col;
            if result_slots.contains(&(holder_id.clone(), info.line))
                || conditional_stores.contains(&(info.loan, holder_id.clone())) { continue; }
            if holder_id == lender_col || opaque_item(info.loan, &holder_id) { continue; }
            // Confirm `holder_col` actually receives this loan on `info.line`
            // (filtering out later copies also listed in `via_call`).
            // (What the holder's column holds after the row, by the
            // row's state key for that column.)
            let holds_after = |loan: usize| row_data.is_some_and(|r|
                r.after.holds.get(&holder_col).is_some_and(|ls| ls.contains(&loan)));
            let held_on_row = holds_after(info.loan) || row_data.is_some_and(|r|
                r.after.lent.values().flatten().any(|l| l.loan == info.loan
                    && (l.holder == *holder_name || l.holder == holder_col)));
            if !held_on_row { continue; }
            let superseded = facts.loans.iter().any(|other| other.loan != info.loan && other.runs
                && other.line == info.line && other.via_call.contains(holder_place)
                && other.made_through.contains(&info.loan));
            if superseded { continue; }
            let lender_ep = Endpoint::Place(lender_col.clone());
            if arrows.iter().any(|a| matches!(a, Arrow::Borrow { lender, holder, row, kind }
                if lender == &lender_ep && same_holder(holder, &holder_id) && *row == info.line && *kind == info.kind.as_str())) { continue; }
            // (K2, lfG1, D2: a `&mut` argument the call leaves as it
            // was and stores nothing into, `bag.inspect(&inspected)`,
            // `only_return(&mut slot, &b)`: the signature ties the
            // loan to it, but it receives no reference. Its stroke
            // says it stays borrowed while the holder is in use; no
            // arrow says the holder got the loan.)
            let is_call_arg = |call_loc: Location| {
                let TerminatorKind::Call { args, .. } = &body[call_loc.block].terminator().kind else { return false };
                args.iter().filter_map(|a| a.node.place()).any(|p| p.local == holder_column.local
                    || flow.flow.value(p, call_loc, crate::facts::flow::Stop::Contents).alternatives.iter().any(|v| match &v.origin {
                        crate::facts::flow::Origin::Place(q) => q.local == holder_column.local,
                        crate::facts::flow::Origin::Borrow { referent, .. } => matches!(&**referent,
                            crate::facts::flow::Origin::Place(q) if q.local == holder_column.local),
                        _ => false,
                    }))
            };
            if via_call.is_some_and(|(call, _, _)| call.holders.as_ref().is_some_and(|h|
                !h.stores.iter().any(|st| holder_place == &st.holder_place || holder_place == &st.destination.id())
                && h.result.as_ref().is_none_or(|r| holder_place != &r.destination.id())
                && match h.receiver.as_ref().filter(|recv| holder_column.place == recv.place.id()) {
                    Some(recv) => recv.unchanged,
                    // (Another argument of a function whose body the
                    // facts summarize, `return_sources`: its stores
                    // are known, and none is into the holder. Only for
                    // an actual argument of the call, never a binding
                    // wrapping the call's return value like `Some(f(&*r))`.)
                    None => call.return_sources.is_some() && is_call_arg(call.location),
                })) {
                tied_only.insert((info.loan, holder_column.place.clone()));
                continue;
            }
            let holder = via_call.map_or_else(|| Endpoint::Place(holder_id.clone()), |(call, _, _)| stored_through(call.location, &holder_id));
            let arrow = Arrow::Borrow { lender: lender_ep, holder, kind: info.kind.as_str(), row: info.line };
            let mut rec = bctx.record(&arrow, None, None, Some(if info.kind == FactBorrowKind::Mut { "mut" } else { "shared" }));
            rec.at = info.issue;
            rec.via = via_name.clone();
            rec.unwrap_reference = via_call.is_some_and(|(call, ..)| unwrap_reference(tcx,body,call.location));
            rec.takes_option = via_call.is_some_and(|(call, _, _)| {
                let TerminatorKind::Call { args, .. } =
                    &body[call.location.block].terminator().kind
                else {
                    return false;
                };
                args.first()
                    .and_then(|a| a.node.ty(body, tcx).ty_adt_def())
                    .is_some_and(|adt| tcx.is_diagnostic_item(rustc_span::sym::Option, adt.did()))
            });
            rec.provenance_known = via_call.is_some_and(|(call, _, _)| call.return_lender.is_some()
                || match &body[call.location.block].terminator().kind {
                    TerminatorKind::Call { func, args, destination, .. } =>
                        call_result_referent(tcx, body, &flow, call.location, func, args, *destination, &[], call.return_sources.as_ref())
                            .is_some_and(|p| Some(p.local) == info.lender_local
                                && lender_place.is_none_or(|q| p.projection.starts_with(q.projection.as_slice())
                                    || q.projection.starts_with(p.projection.as_slice()))),
                    _ => false,
                }
                || is_stored_through(call.location, &holder_id)
                || is_argument_storage(call.location, &holder_id)
                || call.holders.as_ref().and_then(|h| h.receiver.as_ref()).is_some_and(|recv|
                    holder_column.place == recv.place.id() && recv.loans.iter().any(|rl| rl.loan == info.loan && rl.newly_held)));
            // (agg5, #1570: a shared reborrow through a reference,
            // `vr.push(r)` with `r: &String` made from `&mut s`,
            // stored by the call: the mutable loans the reference
            // held where it was taken (`made_through`, borrowck's
            // reborrow chain), which the holder holds after the row.
            // The storer and each lender by their compiler places.)
            let storer = row_calls.iter().find(|(c, _, _)| c.holders.as_ref().and_then(|h| h.receiver.as_ref())
                .is_some_and(|recv| holder_column.place == recv.place.id() && !recv.unchanged)).map(|(_, name, _)| name.clone());
            rec.stored_by = storer.clone();
            if let (true, Some(storer)) = (info.kind != FactBorrowKind::Mut, storer) {
                let mut kept: Vec<usize> = Vec::new();
                for &through in &info.made_through {
                    let Some(made) = facts.loans.iter().find(|i| i.loan == through && i.runs && i.kind == FactBorrowKind::Mut
                        && matches!(i.source, LoanSource::Borrow | LoanSource::Untracked)) else { continue };
                    if !holds_after(through) { continue; }
                    let made_lender = borrowed_place(tcx, body, bwf, made).and_then(|p| facts.column(&PlaceId::new(tcx, p)))
                        .or_else(|| made.lender_local.and_then(|l| facts.column(&PlaceId::local(l))));
                    if made_lender.is_some_and(|c| c.place != holder_column.place) && !kept.contains(&through) { kept.push(through); }
                }
                if !kept.is_empty() { rec.stored_keeps = Some((storer, kept)); }
            }
            rec.loan = Some(info.loan);
            rec.to_places = vec![holder_column.place.clone()];
            rec.destination_place = Some(holder_place.clone());
            rec.place = lender_place.map(|p| format!("{p:?}"));
            rec.source_place = lender_place.zip(info.issue).map(|(p, at)| bctx.source_place(p, at));
            let resolved = lender_place.and_then(|p| resolved_place_label(tcx, body, facts, p));
            rec.place_label = resolved.as_ref().map(|(l, _)| l.clone());
            rec.place_words = lender_place.and_then(|p| record_place_phrase(tcx, body, facts, p));
            rec.projected = resolved.is_some_and(|(_, proj)| proj);
            arrow_records.push(rec);
            record_locs.push(info.issue);
            arrows.push(arrow);
        }
    }
}

/// Stage 8 output: fork rows, return rows, function parameters, loop branches,
/// continuations, resumes, leaving/returning arms, merge targets, HIR exits, and
/// exit storage ends.
struct RouteSetup {
    fork_rows: Vec<(rustc_hir::HirId, usize)>,
    params: BTreeMap<PlaceId, ParamPart>,
    loop_branches: Vec<rustc_hir::HirId>,
    continuations: Vec<SourceArm>,
    resumes: Vec<(SourceArm, rustc_middle::mir::Location)>,
    leaving_arms: Vec<SourceArm>,
    targets: Vec<(rustc_middle::mir::Location, usize, Vec<SourceArm>, Vec<SegmentPoint>)>,
    exits: Vec<HirExit>,
    returning_arms: Vec<SourceArm>,
    exit_storage_ends: Vec<(SourceArm, Vec<Local>)>,
}

impl RouteSetup {
    /// Computes exit rows for a leaving arm, matching the `exit_rows_of` helper.
    fn exit_rows_of(&self, tcx: TyCtxt<'_>, arm: SourceArm) -> Vec<(usize, rustc_hir::HirId)> {
        let exits = &self.exits;
        let mut rows: Vec<(usize, rustc_hir::HirId)> = exits.iter().filter(|e| e.arm == Some(arm) && matches!(e.kind, ExitKind::Break | ExitKind::Continue))
            .filter_map(|e| e.target.filter(|&t| t == arm.branch || tcx.hir_parent_iter(arm.branch).any(|(id, _)| id == t)).map(|t| (e.row, t))).collect();
        rows.sort_by_key(|(row, _)| *row);
        rows.dedup_by_key(|(row, _)| *row);
        rows
    }
}

/// Stage 8a: computes branch fork rows, return rows, static and parameter entry/exit
/// extra effects, parameter metadata, loop branches, and continuation arms.
fn collect_params_and_continuations<'a, 'tcx>(
    bctx: &BuildCtx<'a, 'tcx>,
    st: &mut BuildState<'a, 'tcx>,
) -> RouteSetup {
    let tcx = bctx.tcx;
    let body = bctx.body;
    let facts = bctx.facts;
    let function = bctx.function;
    let samples = &bctx.prep.samples[..];
    let statics = &bctx.scan.statics;
    let extra = &mut st.extra;
    let mut effects = &mut st.effects;
    // The row of each branch's first test: where a place that forks
    // there splits.
    let mut fork_rows: Vec<(rustc_hir::HirId, usize)> = Vec::new();
    for switch in &facts.switches {
        let Some(branch) = switch.branch else { continue };
        let span = body.source_info(switch.edge.switch).span.source_callsite();
        let line = tcx.row_of(span).0;
        match fork_rows.iter_mut().find(|(b, _)| *b == branch) {
            Some((_, row)) => *row = (*row).min(line),
            None => fork_rows.push((branch, line)),
        }
    }
    // D9: a parameter has no storage statements. Its scope ends where
    // the function returns, on the line of the `return` terminator (the
    // closing brace), with no drop for a Copy value or a reference.
    let returns_to_caller = |kind: &TerminatorKind<'_>| {
        matches!(kind, TerminatorKind::Return)
            || matches!(kind, TerminatorKind::TailCall { .. })
                && !tcx.erase_and_anonymize_regions(body.return_ty()).is_privately_uninhabited(tcx, body.typing_env(tcx))
    };
    let mut return_rows: Vec<usize> = body.basic_blocks.iter().filter(|data| !data.is_cleanup
        && returns_to_caller(&data.terminator().kind)).map(|data| bctx.line_of(data.terminator().source_info.span)).collect();
    return_rows.sort_unstable();
    return_rows.dedup();
    // A static the function uses is drawn with it and never dropped: its
    // column ends where the function returns.
    let mut static_defs: Vec<_> = statics.values().copied().collect();
    static_defs.sort_by_key(|def| (def.krate.as_u32(), def.index.as_u32()));
    static_defs.dedup();
    for def in static_defs {
        let name = tcx.def_path_str(def);
        for &row in &return_rows {
            push_effect(&mut effects, ModelEffect { place: name.clone(), kind: "ScopeEnd", row,
                hir: hir_label(tcx.local_def_id_to_hir_id(function.body.expect_local())), ancestors: Vec::new() });
        }
    }
    // gd1: a parameter's scope ends at the function's closing brace only
    // where some path gets there without a written exit (a `return` or
    // a `?` states its own scope ends on its row): a body whose every
    // path returns early, or loops until it does, never reaches it. The
    // normal end writes the return place outside every exit expression.
    let param_end_rows: Vec<usize> = {
        struct Exits(Vec<rustc_span::Span>);
        impl<'v> rustc_hir::intravisit::Visitor<'v> for Exits {
            fn visit_expr(&mut self, e: &'v rustc_hir::Expr<'v>) {
                match e.kind {
                    rustc_hir::ExprKind::Closure(..) => return,
                    rustc_hir::ExprKind::Ret(_) | rustc_hir::ExprKind::Match(_, _, rustc_hir::MatchSource::TryDesugar(_)) => self.0.push(e.span),
                    _ => {}
                }
                rustc_hir::intravisit::walk_expr(self, e);
            }
        }
        let mut exits = Exits(Vec::new());
        let value = tcx.hir_body_owned_by(function.body.expect_local()).value;
        rustc_hir::intravisit::Visitor::visit_expr(&mut exits, value);
        let reachable: BTreeSet<rustc_middle::mir::BasicBlock> = rustc_middle::mir::traversal::reachable(body).map(|(bb, _)| bb).collect();
        let outside_exits = |span: rustc_span::Span| !exits.0.iter().any(|x| x.contains(span.source_callsite()));
        let normal_end = body.basic_blocks.iter_enumerated().filter(|(bb, data)| !data.is_cleanup && reachable.contains(bb))
            .any(|(_, data)| data.statements.iter().any(|st| matches!(&st.kind, StatementKind::Assign(a)
                    if a.0.local == rustc_middle::mir::RETURN_PLACE && a.0.projection.is_empty()) && outside_exits(st.source_info.span))
                || matches!(&data.terminator().kind, TerminatorKind::Call { destination, .. }
                    if destination.local == rustc_middle::mir::RETURN_PLACE && destination.projection.is_empty())
                    && outside_exits(data.terminator().source_info.span));
        // (An exit that is the body's own last expression, `return x;`,
        // leaves at the closing brace: that end stays there.)
        let tail = match value.kind {
            rustc_hir::ExprKind::Block(block, _) => block.expr.or_else(|| match block.stmts.last()?.kind {
                rustc_hir::StmtKind::Expr(e) | rustc_hir::StmtKind::Semi(e) => Some(e),
                _ => None,
            }).map(|e| e.span),
            _ => Some(value.span),
        };
        let tail_exit = tail.is_some_and(|t| exits.0.contains(&t));
        if normal_end || exits.0.is_empty() || tail_exit { return_rows.clone() } else { Vec::new() }
    };
    // Parameters hold their values from the function's first line.
    let mut params = BTreeMap::new();
    for arg in body.args_iter() {
        if let Some(name) = facts.bindings.locals.get(&arg) {
            // Only the root MIR parameter gets `fn_entry` (the caller's
            // L-arrow). Its projected field columns (`pair.1`, `p.x`) are
            // initialized as parts of that aggregate (`fn_entry_field`),
            // never as separate copies or parameters from the caller.
            let copy = tcx.type_is_copy_modulo_regions(body.typing_env(tcx), tcx.erase_and_anonymize_regions(body.local_decls[arg].ty));
            params.insert(PlaceId::local(arg), ParamPart { arg: name.clone(), name: name.clone(), place: PlaceId::local(arg), whole: true, copy });
            extra.entry(name.clone()).or_default().push((function.line, EffectKind::Init, "fn_entry", None));
            // (gd1: only where some path reaches the closing brace,
            // `param_end_rows`; mf7: not on a return every path to which drops the
            // parameter on an early exit first, a `?`'s return out of a
            // `loop` with no `break`: its scope ended at that exit's drop
            // (the facts' `Drop.early_exit`), and the closing brace is
            // never reached normally.)
            // (The parameter's own early-exit drops: another place's, a
            // loop body's local dropped at a `break`, marks no exit from the
            // function. A Copy parameter has none, and keeps its end.)
            let exit_drops: BTreeSet<rustc_middle::mir::BasicBlock> = facts.rows.iter().flat_map(|r| &r.facts)
                .filter(|e| matches!(&e.fact, Fact::Drop { path, early_exit: Some(_), .. } if path == name || path.starts_with(&format!("{name}."))))
                .map(|e| e.occurrence.at.block).collect();
            let dropped_before = |ret: rustc_middle::mir::BasicBlock| {
                let predecessors = crate::facts::graph::Inputs(body);
                let (mut work, mut seen) = (vec![ret], BTreeSet::new());
                while let Some(bb) = work.pop() {
                    if !seen.insert(bb) || exit_drops.contains(&bb) { continue; }
                    if bb == rustc_middle::mir::START_BLOCK { return false; }
                    work.extend(predecessors[bb].iter().copied().filter(|p| !body[*p].is_cleanup));
                }
                true
            };
            // (Nor on a return only a call that never returns leads to.)
            let exits: Vec<usize> = param_end_rows.iter().copied().filter(|&row| {
                let returns: Vec<_> = body.basic_blocks.iter_enumerated()
                    .filter(|&(bb, data)| !data.is_cleanup
                        && returns_to_caller(&data.terminator().kind)
                        && bctx.line_of(data.terminator().source_info.span) == row && !dropped_before(bb))
                    .map(|(bb, _)| body.terminator_loc(bb)).collect();
                if returns.is_empty() { return false; }
                st.param_exits.insert((arg, row), returns);
                true
            }).collect();
            extra.entry(name.clone()).or_default().extend(exits.iter().map(|&row| (row, EffectKind::ScopeEnd, "fn_exit", None)));
            let fields: Vec<_> = facts.columns.iter().filter(|c| c.local == arg && c.kind == ColumnKind::Field).collect();
            for column in fields {
                let field = column.name.clone();
                params.entry(column.place.clone()).or_insert(ParamPart { arg: name.clone(), name: field.clone(), place: column.place.clone(), whole: false, copy });
                extra.entry(field.clone()).or_default().push((function.line, EffectKind::Init, "fn_entry_field", None));
                extra.entry(field).or_default().extend(exits.iter().map(|&row| (row, EffectKind::ScopeEnd, "fn_exit", None)));
            }
        }
    }
    // A loop's arm that continues after it to the function's end is its
    // parent leg going on, not an arm of its own: every arm on the leg
    // of the function's last exit (code after a joined branch runs on
    // the leg the branch left, so only such continuations remain).
    // Loop tests: a branch whose switch lies in a natural loop and
    // dominates the loop's back edge (it decides each pass).
    // geo8 (#2028): the arms of a branch written in a loop's body that
    // every path round the loop runs (their entry dominates the back
    // edge's source): the pass's own arms, which go round.
    let mut pass_arms: Vec<(rustc_hir::HirId, usize)> = Vec::new();
    let arm_indices: Vec<(rustc_hir::HirId, usize)> = facts.switches.iter().filter_map(|sw| Some((sw.branch?, sw.arm?))).collect();
    let loop_branches: Vec<rustc_hir::HirId> = {
        let doms = body.basic_blocks.dominators();
        let back_edges: Vec<(rustc_middle::mir::BasicBlock, rustc_middle::mir::BasicBlock)> = body.basic_blocks.iter_enumerated()
            .flat_map(|(from, data)| crate::facts::graph::borrow_edges(data.terminator()).map(move |to| (from, to)))
            .filter(|&(from, to)| doms.dominates(to, from)).collect();
        // (Not a branch with a `break` out of a labelled block written in
        // that loop: both of its ways go on in the same pass.)
        let stays = |branch: rustc_hir::HirId| crate::text_oracle::v2::enabled() && tcx.hir_parent_iter(branch)
            .find(|(_, n)| matches!(n, rustc_hir::Node::Expr(e) if matches!(e.kind, rustc_hir::ExprKind::Loop(..))))
            .is_some_and(|(pass, _)| arm_indices.iter().filter(|(b, _)| *b == branch).any(|&(branch, index)|
                arm_block_target(tcx, SourceArm { branch, index }).is_some_and(|block| tcx.hir_span(pass).source_callsite().contains(block))));
        let mut out = Vec::new();
        for switch in &facts.switches {
            let Some(branch) = switch.branch else { continue };
            let at = switch.edge.switch.block;
            if !out.contains(&branch) && !stays(branch) && back_edges.iter().any(|&(latch, head)| doms.dominates(head, at) && doms.dominates(at, latch)) {
                out.push(branch);
            }
            if let Some(arm) = switch.arm.filter(|_| back_edges.iter().any(|&(latch, head)| doms.dominates(head, at)
                && doms.dominates(switch.edge.successor, latch))) {
                if !pass_arms.contains(&(branch, arm)) { pass_arms.push((branch, arm)); }
            }
        }
        out
    };
    // A loop has no join: its arm that continues to the function's end
    // is the parent leg going on, not an arm of its own (the arms on the
    // legs that reach a `return`; code after a joined branch already runs
    // on the leg the branch left). Other branches whose arms leave
    // (`break 'blk`, `else { return }`) keep their arms: see the report.
    let returns: BTreeSet<rustc_middle::mir::Location> = body.basic_blocks.iter_enumerated()
        .filter(|(_, data)| !data.is_cleanup && matches!(data.terminator().kind, TerminatorKind::Return))
        .map(|(block, _)| body.terminator_loc(block)).collect();
    let mut at_exit: Vec<&Sample> = samples.iter().filter(|sample| point_locations(sample.output).iter()
        .chain(point_locations(sample.input).iter()).any(|l| returns.contains(l))).collect();
    if at_exit.is_empty() {
        let last = samples.iter().map(|sample| sample.row).max();
        at_exit = samples.iter().filter(|sample| Some(sample.row) == last).collect();
    }
    let mut continuations: Vec<SourceArm> = Vec::new();
    for sample in at_exit {
        // (Not an arm whose way out is a `return`, written or a `?`'s:
        // it leaves the function, not the loop.)
        // (geo8, #2028: nor the arm of an `if` or `match` written in a loop
        // that every pass round it runs, an `if let` whose `else` returns:
        // it reaches the function's end only through a `break` nested in
        // it, and it goes round, not on. Only where every other arm of it
        // leaves the function, its `else { return … }`: that is what makes
        // it decide each pass.)
        let written = |branch: rustc_hir::HirId| matches!(tcx.hir_node(branch), rustc_hir::Node::Expr(rustc_hir::Expr {
            kind: rustc_hir::ExprKind::If(..) | rustc_hir::ExprKind::Match(_, _, rustc_hir::MatchSource::Normal), .. }));
        let siblings_return = |arm: &SourceArm| { let others: Vec<usize> = pass_arms.iter().chain(arm_indices.iter())
            .filter(|(b, i)| *b == arm.branch && *i != arm.index).map(|(_, i)| *i).collect::<BTreeSet<_>>().into_iter().collect();
            !others.is_empty() && others.iter().all(|&i| arm_only_returns(tcx, SourceArm { branch: arm.branch, index: i })) };
        for arm in sample.leg.iter().filter(|arm| loop_branches.contains(&arm.branch) && !arm_only_returns(tcx, **arm)
            && !(written(arm.branch) && pass_arms.contains(&(arm.branch, arm.index)) && siblings_return(arm))) {
            if !continuations.contains(arm) { continuations.push(*arm); }
        }
    }
    // geo7e (#2021): likewise a `while` test's arm on code written after
    // the loop (outside the loop expression's span) before the leg
    // leaves it: a `while` in a block that goes on after it, `else { …;
    // while c { … } let b = …; }`, whose exit path carries the arm until
    // the join of the branch around it. Past the loop it is the leg the
    // loop left going on, as at the function's level. (Only the exit arm
    // of a `while`'s or `while let`'s test, its condition's false edge,
    // which has no rows of its own: a `match` or `if` in a loop keeps its
    // arms past it, and a `break` out of the pass arm is drawn as one.
    // And only a loop test, `loop_branches`: a `while` whose body always
    // leaves never goes round, and its exits don't meet.)
    let while_test = |branch: rustc_hir::HirId| matches!(tcx.hir_node(branch),
        rustc_hir::Node::Expr(rustc_hir::Expr { kind: rustc_hir::ExprKind::Loop(_, _, rustc_hir::LoopSource::While, _), .. }));
    for sample in samples {
        let Some(at) = point_locations(sample.output).first().copied() else { continue };
        if body.basic_blocks[at.block].is_cleanup { continue; }
        let span = body.source_info(at).span.source_callsite();
        if span.is_dummy() { continue; }
        for arm in sample.leg.iter().filter(|arm| while_test(arm.branch) && arm.index == 1 && loop_branches.contains(&arm.branch)) {
            if !tcx.hir_span(arm.branch).source_callsite().contains(span) && !continuations.contains(arm) {
                continuations.push(*arm);
            }
        }
    }
    let _ = return_rows;
    RouteSetup {
        fork_rows,
        params,
        loop_branches,
        continuations,
        resumes: Vec::new(),
        leaving_arms: Vec::new(),
        targets: Vec::new(),
        exits: Vec::new(),
        returning_arms: Vec::new(),
        exit_storage_ends: Vec::new(),
    }
}

/// Stage 8b: identifies arm resume points, leaving/returning arms, merge targets,
/// macro arms, HIR exits, and exit storage ends, populating `route_setup`.
fn collect_leaving_arms_and_targets<'a, 'tcx>(
    bctx: &BuildCtx<'a, 'tcx>,
    route_setup: &mut RouteSetup,
) {
    let tcx = bctx.tcx;
    let body = bctx.body;
    let facts = bctx.facts;
    let function = bctx.function;
    let decided = &bctx.prep.decided;
    let samples = &bctx.prep.samples[..];
    let loop_branches = &route_setup.loop_branches;
    let continuations = &mut route_setup.continuations;
    // Break targets: in a branch one of whose arms never exits normally
    // (it leaves through `break 'blk`, `return`, `continue` or `?`: it
    // has an arm entry and no arm exit), the arm that exits normally is
    // the parent leg going on after its exit, until the break target
    // where the merged state arrives (`'blk: { if c { break 'blk 1; }
    // drop(s); 2 }`, `let … else { return }`). Before its exit it stays an
    // arm. Loops are handled above.
    let mut resumes: Vec<(SourceArm, rustc_middle::mir::Location)> = Vec::new();
    // Arms that never exit normally (they leave through `return`,
    // `break`, `continue` or `?`).
    let mut leaving_arms: Vec<SourceArm> = Vec::new();
    {
        let mut entered: Vec<SourceArm> = Vec::new();
        let mut exited: Vec<(SourceArm, Option<rustc_middle::mir::Location>)> = Vec::new();
        for sample in samples {
            match sample.boundary {
                LegBoundary::ArmEntry(arm) if !entered.contains(&arm) => entered.push(arm),
                LegBoundary::ArmExit(arm) if !exited.iter().any(|(a, _)| *a == arm) => {
                    let to = match sample.output { SegmentPoint::Edge { to, .. } => Some(to), other => point_locations(other).first().copied() };
                    exited.push((arm, to));
                }
                _ => {}
            }
        }
        let mut branches_seen: Vec<rustc_hir::HirId> = entered.iter().map(|a| a.branch).collect();
        branches_seen.dedup();
        for branch in branches_seen {
            if loop_branches.contains(&branch) { continue; }
            // (An arm leaves only if it never reaches the branch's MIR join:
            // an or-pattern's arm can lack an arm-exit sample and still
            // join normally.)
            let join = facts.legs.join(branch);
            // (The join can sit after the start of the block the arms
            // jump to: `let s = if c { f() } else { g() };` joins at the
            // binding's read, after the block's first statement.)
            let reaches_join = |arm: &SourceArm| join.is_some_and(|j| samples.iter().any(|s| s.leg.contains(arm)
                && matches!(s.output, SegmentPoint::Edge { to, .. } if to.block == j.block && to.statement_index <= j.statement_index)));
            // (An arm with no sample past its entry can't be seen to leave.)
            let observed = |arm: &SourceArm| samples.iter().any(|s| s.leg.contains(arm) && s.boundary != LegBoundary::ArmEntry(*arm));
            // (A `?`'s arm that doesn't return is the expression's value:
            // its path goes on in the code around the `?`, which MIR
            // joins nothing to; it never leaves.)
            let try_value = |a: &SourceArm| matches!(tcx.hir_node(a.branch), rustc_hir::Node::Expr(rustc_hir::Expr {
                kind: rustc_hir::ExprKind::Match(_, _, rustc_hir::MatchSource::TryDesugar(_)), .. })) && !arm_only_returns(tcx, *a);
            // (Nor does an arm whose path goes on to the test of the branch's
            // value without a jump there, because no other arm meets it:
            // `c && (if n > 3 { break } else { s.len() > 1 })`.)
            // (Not the test that leads into a written arm.)
            let enters = |arm: &SourceArm, at: rustc_middle::mir::Location| !try_value(arm)
                && facts.switches.iter().any(|s| s.branch == Some(branch) && s.edge.switch.block == at.block);
            let outside = |arm: &SourceArm| samples.iter().filter(|s| s.leg.contains(arm)).filter_map(|s| point_locations(s.input).first().copied())
                .find(|&at| !enters(arm, at) && !crate::facts::control::enclosing_arms(tcx, body.location_to_hir_id(at), false).contains(arm));
            let value = |a: &SourceArm| try_value(a) || crate::text_oracle::v2::enabled() && join.is_none() && outside(a).is_some_and(|at| body.source_info(at).span == tcx.hir_span(branch)
                && body.stmt_at(at).right().is_some_and(|end| matches!(end.kind, rustc_middle::mir::TerminatorKind::SwitchInt { .. })));
            let leaving_here: Vec<SourceArm> = entered.iter().copied()
                .filter(|a| a.branch == branch && !exited.iter().any(|(e, _)| e == a) && !reaches_join(a) && observed(a) && !value(a)).collect();
            let leaves = !leaving_here.is_empty();
            // (Its path goes on as the leg the `?` is on from the first
            // point of it outside the arm's code, the `?` expression's
            // use: the arm resumes that leg there.)
            if leaves {
                for arm in entered.iter().copied().filter(|a| a.branch == branch && value(a) && facts.legs.arm(*a).is_some()) {
                    if let Some(to) = outside(&arm) { resumes.push((arm, to)); }
                }
            }
            leaving_arms.extend(leaving_here);
            let mut normal = exited.iter().filter(|(a, _)| a.branch == branch);
            if let (true, Some(&(arm, Some(to))), None) = (leaves, normal.next(), normal.next()) {
                resumes.push((arm, to));
            }
        }
    }
    // The break targets themselves: where an edge out of a leaving arm
    // meets an edge from a leg without it. The merged state of every
    // incoming edge starts there, on the row of the latest incoming edge
    // (the block's closing brace).
    let mut targets: Vec<(rustc_middle::mir::Location, usize, Vec<SourceArm>, Vec<SegmentPoint>)> = Vec::new();
    {
        let leaving: Vec<SourceArm> = resumes.iter().flat_map(|(resumed, _)| samples.iter()
            .filter_map(move |s| match s.boundary { LegBoundary::ArmEntry(a) if a.branch == resumed.branch && a != *resumed => Some(a), _ => None }))
            // (An arm that breaks out of a labelled block meets the others at
            // the block's end, also where several arms go on in it, or the
            // `break` leaves a loop on the way.)
            .chain(samples.iter().filter_map(|s| match s.boundary { LegBoundary::ArmEntry(a) if crate::text_oracle::v2::enabled() && arm_block_target(tcx, a).is_some() => Some(a), _ => None }))
            .collect();
        // (And a branch every arm of which leaves through a `break` out
        // of one labelled block, `'b: { if c { …; break 'b; } else {
        // break 'b; } }`: no arm resumes the leg the branch left, and
        // their edges meet where the block ends, on that leg.)
        let block_breaks: Vec<SourceArm> = leaving_arms.iter().copied().filter(|a| {
            let target = arm_block_target(tcx, *a);
            let siblings: Vec<&SourceArm> = leaving_arms.iter().filter(|b| b.branch == a.branch).collect();
            target.is_some() && siblings.len() == hir_arm_count(tcx, a.branch)
                && siblings.iter().all(|b| arm_block_target(tcx, **b) == target)
        }).collect();
        for sample in samples {
            let SegmentPoint::Edge { to, .. } = sample.output else { continue };
            let block_break = sample.leg.iter().position(|a| block_breaks.contains(a));
            if !sample.leg.iter().any(|a| leaving.contains(a)) && block_break.is_none() { continue; }
            let incoming: Vec<&Sample> = samples.iter().filter(|o| matches!(o.output, SegmentPoint::Edge { to: t, .. } if t == to)).collect();
            let leg = match incoming.iter().find(|o| !o.leg.iter().any(|a| leaving.contains(a) || block_breaks.contains(a))) {
                // (A `break` that leaves a loop on the way isn't on the arm
                // the loop itself ends by: they meet on the leg before it.)
                Some(other) => other.leg.iter().copied().take_while(|a| !crate::text_oracle::v2::enabled() || !loop_branches.contains(&a.branch) || sample.leg.contains(a)
                    || !sample.leg.iter().any(|b| b.branch == a.branch)).collect(),
                // (Every edge into the target is one of the block's
                // `break`s: the leg the branch left goes on there.)
                None => match block_break {
                    Some(i) if incoming.iter().all(|o| o.leg.get(i).is_some_and(|a| block_breaks.contains(a) && a.branch == sample.leg[i].branch)) => sample.leg[..i].to_vec(),
                    _ => continue,
                },
            };
            // (On the row of the latest incoming edge, or of the code its
            // block runs before it: a storage end MIR gives the block's
            // closing brace runs before the edge into the target.)
            let before_edge = |o: &Sample| match o.output {
                SegmentPoint::Edge { from, .. } => samples.iter().filter(|s| s.leg == o.leg && point_locations(s.output).first()
                    .is_some_and(|l| l.block == from.block && l.statement_index <= from.statement_index)).map(|s| s.row).max(),
                _ => None,
            };
            let row = incoming.iter().map(|o| o.row.max(before_edge(o).unwrap_or(0))).max().unwrap_or(sample.row);
            if !targets.iter().any(|(t, _, _, _)| *t == to) {
                targets.push((to, row, leg, incoming.iter().map(|o| o.output).collect()));
            }
        }
    }
    // Leaving arms whose path ends the function: from the arm's last
    // edge, single successors (gotos, drops, storage ends) reach the
    // `return`.
    let leads_to_return = |block: rustc_middle::mir::BasicBlock| crate::facts::flow::single_successor_chain(body, block, false)
        .last().is_some_and(|&b| matches!(body.basic_blocks[b].terminator().kind, TerminatorKind::Return));
    // A branch a macro expands to (`assert_eq!`'s `match` and `if`) is
    // no conditional in the code a student reads: its arms that go on
    // are the leg it left going on, as a loop's are. (Its arms that
    // leave, a `panic!`, stay legs of their own and end.)
    // (An arm goes on when its path can still reach the function's
    // `return`; a `panic!` arm's can't: it diverges.)
    let reaches_return = |from: rustc_middle::mir::BasicBlock| {
        let (mut seen, mut queue) = (BTreeSet::new(), vec![from]);
        while let Some(b) = queue.pop() {
            if body.basic_blocks[b].is_cleanup || !seen.insert(b) { continue; }
            if matches!(body.basic_blocks[b].terminator().kind, TerminatorKind::Return) { return true; }
            queue.extend(crate::facts::graph::borrow_edges(body.basic_blocks[b].terminator()));
        }
        false
    };
    let mut macro_arms: Vec<SourceArm> = Vec::new();
    for sample in samples {
        for arm in &sample.leg {
            if continuations.contains(arm) || macro_arms.contains(arm) || !is_macro_expansion(tcx.hir_span(arm.branch)) { continue; }
            macro_arms.push(*arm);
            let block = samples.iter().filter(|s| s.leg.contains(arm))
                .find_map(|s| point_locations(s.output).last().map(|l| l.block));
            if block.is_some_and(&reaches_return) { continuations.push(*arm); }
        }
    }
    leaving_arms.retain(|arm| !continuations.contains(arm));
    // The exits written in the body (`break`, `continue`, `return`,
    // `?`), each with the innermost decided arm it is written in.
    let exits = hir_exits(tcx, function.body.expect_local(), &decided);
    let returning_arms: Vec<SourceArm> = leaving_arms.iter().copied().filter(|arm| samples.iter()
        .filter(|s| s.leg.contains(arm)).filter_map(|s| match s.output { SegmentPoint::Edge { to, .. } => Some(to.block), _ => None })
        .last().is_some_and(&leads_to_return)).collect();
    // Leaving arms that `break` or `continue`: the locals whose storage
    // ends on the way out (from the arm's last edge, single successors
    // until the path meets another or returns), of those declared in
    // the loop or block the arm's exit leaves: one declared outside it
    // goes on past the exit.
    let exit_storage_ends: Vec<(SourceArm, Vec<Local>)> = leaving_arms.iter().copied()
        .filter(|arm| !returning_arms.contains(arm)).filter_map(|arm| {
            let block = samples.iter().filter(|s| s.leg.contains(&arm))
                .filter_map(|s| match s.output { SegmentPoint::Edge { to, .. } => Some(to.block), _ => None }).last()?;
            let mut ended: Vec<Local> = crate::facts::flow::single_successor_chain(body, block, true).into_iter()
                .flat_map(|b| body.basic_blocks[b].statements.iter().filter_map(|st| match st.kind { StatementKind::StorageDead(l) => Some(l), _ => None }))
                .collect();
            let left: Vec<rustc_span::Span> = exits.iter().filter(|e| e.arm == Some(arm) && matches!(e.kind, ExitKind::Break | ExitKind::Continue))
                .filter_map(|e| e.target).map(|t| tcx.hir_span(t).source_callsite()).collect();
            if !left.is_empty() {
                ended.retain(|l| left.iter().any(|t| t.contains(body.local_decls[*l].source_info.span.source_callsite())));
            }
            (!ended.is_empty()).then_some((arm, ended))
        }).collect();
    let _ = macro_arms;
    route_setup.resumes = resumes;
    route_setup.leaving_arms = leaving_arms;
    route_setup.targets = targets;
    route_setup.exits = exits;
    route_setup.returning_arms = returning_arms;
    route_setup.exit_storage_ends = exit_storage_ends;
}

/// The guarded arm an edge enters: the one its dispatch block goes to.
fn guarded_arm_entered<'tcx>(tcx: TyCtxt<'tcx>, body: &Body<'tcx>, point: SegmentPoint) -> Option<SourceArm> {
    let SegmentPoint::Edge { from, to } = point else { return None };
    if !crate::text_oracle::v2::enabled() { return None; }
    let rustc_middle::mir::TerminatorKind::FalseEdge { real_target, .. } = body[from.block].terminator().kind else { return None };
    let arm = crate::facts::control::dispatch_arm(tcx, body, from).filter(|_| real_target == to.block)?;
    let rustc_hir::Node::Expr(expr) = tcx.hir_node(arm.branch) else { return None };
    let rustc_hir::ExprKind::Match(_, arms, _) = expr.kind else { return None };
    arms.get(arm.index)?.guard.is_some().then_some(arm)
}

/// rustc can scope a pattern assignment to its match, especially on
/// the last fallback. The destination is the declared local of this
/// pattern. Only its assignment from the matched place selects this
/// arm. The tests of the pattern still belong to the decision.
fn committed_binding_arm<'tcx>(
    tcx: TyCtxt<'tcx>,
    body: &Body<'tcx>,
    facts: &BodyFacts,
    at: rustc_middle::mir::Location,
    id: rustc_hir::HirId,
) -> Option<SourceArm> {
    let stmt = body[at.block].statements.get(at.statement_index)?;
    let StatementKind::Assign(a) = &stmt.kind else {
        return None;
    };
    let local = a.0.as_local()?;
    match &a.1 {
        Rvalue::Use(op) => { op.place()?; }
        // (A `ref` binding's borrow.)
        Rvalue::Ref(..) if crate::text_oracle::v2::enabled() => {}
        _ => return None,
    }
    let span = stmt.source_info.span;
    if is_macro_expansion(span) {
        return None;
    }
    let ancestry = std::iter::once((id, tcx.hir_node(id))).chain(tcx.hir_parent_iter(id));
    for (branch, node) in ancestry {
        let rustc_hir::Node::Expr(expr) = node else {
            continue;
        };
        let rustc_hir::ExprKind::Match(_, arms, rustc_hir::MatchSource::Normal) = expr.kind else {
            continue;
        };
        if is_macro_expansion(expr.span) {
            return None;
        }
        for (index, arm) in arms.iter().enumerate() {
            if arm.guard.is_some() || !arm.pat.span.contains(span) {
                continue;
            }
            let mut bound = false;
            arm.pat.each_binding(|_, binding, _, _| {
                bound |= facts.bindings.declarations.get(&binding) == Some(&local);
            });
            if bound {
                return Some(SourceArm { branch, index });
            }
        }
        return None;
    }
    None
}

/// The blocks of `arm`'s own path to the join where it meets another arm of
/// its branch: those only it leads to that go on to the join. None if it
/// always leaves (`break`, `return`).
fn steps_to_join(body: &Body<'_>, facts: &BodyFacts, arm: SourceArm) -> BTreeSet<rustc_middle::mir::BasicBlock> {
    if !crate::text_oracle::v2::enabled() { return BTreeSet::new(); }
    let Some(join) = facts.legs.join(arm.branch).map(|at| at.block) else { return BTreeSet::new() };
    let doms = body.basic_blocks.dominators();
    // (`None`: this way in doesn't get there.)
    let steps = |entry: SegmentPoint| {
        let SegmentPoint::Edge { to, .. } = entry else { return None };
        let mut steps = BTreeSet::new();
        let mut work = vec![join];
        while let Some(block) = work.pop() {
            work.extend(crate::facts::graph::borrow_predecessors(body, block).iter().copied().filter(|&from| from != join && doms.dominates(to.block, from) && steps.insert(from)));
        }
        (to.block == join || !steps.is_empty()).then_some(steps)
    };
    let (own, others): (Vec<_>, Vec<_>) = facts.legs.entries().filter(|(a, _)| a.branch == arm.branch).partition(|(a, _)| *a == arm);
    if !others.iter().any(|&(_, entry)| steps(entry).is_some()) { return BTreeSet::new(); }
    own.into_iter().filter_map(|(_, entry)| steps(entry)).flatten().collect()
}

/// Stage 9a: initializes `Routes` with branch exits, continuing/returning arm flags,
/// early-exit paths, loop exit targets, and `for`-loop head metadata.
fn populate_route_exits_and_loops<'a, 'tcx>(
    bctx: &BuildCtx<'a, 'tcx>,
    route_setup: &RouteSetup,
) -> (Routes, BTreeMap<BranchId, (usize, usize)>) {
    let tcx = bctx.tcx;
    let body = bctx.body;
    let facts = bctx.facts;
    let function = bctx.function;
    let decided = &bctx.prep.decided;
    let samples = &bctx.prep.samples[..];
    let terminals = &bctx.prep.terminals;
    let runs = &bctx.scan.runs;
    let loop_branches = &route_setup.loop_branches;
    let continuations = &route_setup.continuations;
    let leaving_arms = &route_setup.leaving_arms[..];
    let targets = &route_setup.targets[..];
    let exits = &route_setup.exits;
    let returning_arms = &route_setup.returning_arms[..];
    let depth = |arm: &SourceArm| tcx.hir_parent_iter(arm.branch).count();
    let mut routes = Routes::default();
    routes.loop_tests = loop_branches.iter().map(|b| branch_key(*b)).collect();
    routes.desugared_tests = loop_branches.iter().copied().filter(|b| match tcx.hir_node(*b) {
        rustc_hir::Node::Expr(e) => match e.kind {
            rustc_hir::ExprKind::If(..) => e.span.is_desugaring(rustc_span::DesugaringKind::WhileLoop),
            rustc_hir::ExprKind::Match(_, _, source) => source != rustc_hir::MatchSource::Normal,
            _ => true,
        },
        _ => true,
    }).map(branch_key).collect();
    // (geo8: a `while`'s switch is keyed by its loop expression, as MIR's
    // `while` lowering names it.)
    routes.while_tests = facts.switches.iter().filter_map(|sw| sw.branch).filter(|b| matches!(tcx.hir_node(*b),
        rustc_hir::Node::Expr(rustc_hir::Expr { kind: rustc_hir::ExprKind::Loop(_, _, rustc_hir::LoopSource::While, _), .. })))
        .map(branch_key).collect();
    for (to, _, leg, incoming) in targets {
        let span = body.source_info(*to).span.source_callsite();
        routes.target_rows.insert(*to, tcx.end_row_of(span).0);
        // If a labelled break and the enclosing branch share a
        // target, the merge belongs on the parent. A sibling arm
        // ending in a call can have no Goto, hence no ArmExit
        // sample. Require its one real return edge, and account for
        // the other incoming edges as exits from different arms.
        let Some(arm) = leg.last() else { continue };
        let Some(join) = facts.legs.join(arm.branch) else { continue };
        if loop_branches.contains(&arm.branch) || join.block != to.block
            || to.statement_index > join.statement_index
        {
            continue;
        }
        let Some(ended) = body[to.block].statements[to.statement_index..join.statement_index]
            .iter().map(|s| match s.kind {
                StatementKind::StorageDead(l) => Some(l),
                _ => None,
            }).collect::<Option<Vec<_>>>() else { continue };
        let mut edges = BTreeSet::new();
        let mut own = Vec::new();
        if incoming.iter().all(|point| {
            let SegmentPoint::Edge { from, to: end } = *point else { return false };
            if end != *to || !edges.insert(from.block) { return false; }
            let Some(ids) = bctx.scan.sample_of.get(point) else { return false };
            let Some((&first, rest)) = ids.split_first() else { return false };
            let src = &samples[first];
            if rest.iter().any(|&id| samples[id].leg != src.leg) { return false; }
            if &src.leg == leg {
                if !matches!(body[from.block].terminator().kind,
                    TerminatorKind::Call { target: Some(target), .. } if target.start_location() == end)
                {
                    return false;
                }
                own.push(*point);
                true
            } else {
                src.leg.iter().any(|s| s.branch == arm.branch && s.index != arm.index)
            }
        }) && edges.len() > 1 && crate::facts::graph::incoming(body, to.block).iter().all(|b| edges.contains(b)) {
            if let [point] = own[..] {
                routes.call_arrivals.insert((leg_label(leg), *to), CallArrival { point, ended });
            }
        }
    }
    for sample in samples {
        let SegmentPoint::Edge { to, .. } = sample.output else { continue };
        // (Not a loop's: its arms go round or leave, they have no join.)
        for arm in sample.leg.iter().filter(|a| !loop_branches.contains(&a.branch)
            && facts.legs.join(a.branch).is_some_and(|j| to.block == j.block && to.statement_index <= j.statement_index)) {
            let entry = (sample.leg.iter().map(|a| leg_label(&[*a])).collect(), leg_label(&[*arm]));
            if !routes.joining.contains(&entry) { routes.joining.push(entry); }
        }
    }
    for arm in returning_arms {
        let Some(block) = samples.iter().filter(|s| s.leg.contains(arm))
            .filter_map(|s| match s.output { SegmentPoint::Edge { to, .. } => Some(to.block), _ => None }).last() else { continue };
        routes.return_chains.insert(leg_label(&[*arm]), crate::facts::flow::single_successor_chain(body, block, false).into_iter().collect());
    }
    // Task B: a loop arm that goes on after the loop (`continuations`)
    // is still its own arm on the code written in it (`break k;`'s
    // move of k): MIR's location there is HIR-enclosed by the arm.
    // (And on every step of its path to the branch's join, whose end MIR
    // gives to no code of the arm: `if c { if d { break; } … } else { … }`
    // goes on past the loop only by the `break` nested in it.)
    let own_steps: BTreeMap<_, _> = continuations.iter().map(|&arm| ((branch_key(arm.branch), arm.index), steps_to_join(body, facts, arm))).collect();
    for (index, sample) in samples.iter().enumerate() {
        let Some(at) = point_locations(sample.output).first().copied() else { continue };
        let hir = body.location_to_hir_id(at);
        let enclosing = crate::facts::control::enclosing_arms(tcx, hir, false);
        // (Only a conditional written in the loop, `if c { break k; }`:
        // a `for` or `while` loop's own head test is no arm of the
        // code a student reads, and a macro's arms go on as its leg.)
        let written = |arm: &SourceArm| loop_branches.contains(&arm.branch) && match tcx.hir_node(arm.branch) {
            rustc_hir::Node::Expr(e) => match e.kind {
                rustc_hir::ExprKind::If(..) => !e.span.is_desugaring(rustc_span::DesugaringKind::WhileLoop),
                rustc_hir::ExprKind::Match(_, _, source) => source == rustc_hir::MatchSource::Normal,
                _ => false,
            },
            _ => false,
        } && !is_macro_expansion(tcx.hir_span(arm.branch));
        // (And what ends on the way into it, a loan only the other path goes
        // on using: the edge from the test is the arm's own path already.)
        let enters = |arm: &SourceArm| crate::text_oracle::v2::enabled() && matches!(sample.boundary, LegBoundary::ArmEntry(a) if a == *arm);
        let mut kept: Vec<SourceArm> = sample.leg.iter().copied().filter(|arm| continuations.contains(arm) && written(arm)
            && (enclosing.contains(arm) || enters(arm) || own_steps[&(branch_key(arm.branch), arm.index)].contains(&at.block))).collect();
        // (A guarded arm's attempt: its pattern's bindings and its guard,
        // on a path the scrutinee's test sent there and no other arm of
        // the branch has taken; in a `match` written in the code, not a
        // macro's, `matches!(v, P if g)`.)
        if let Some(arm) = crate::facts::control::guarded_arm_attempt(tcx, hir, body.source_info(at).span).filter(|arm| decided.contains(&arm.branch)
            && !is_macro_expansion(tcx.hir_span(arm.branch)) && !sample.leg.iter().any(|a| a.branch == arm.branch)) { kept.push(arm); }
        // (Also what ends on the way into it, on the edge from the
        // scrutinee's test to its pattern: only that arm's path is there.)
        else if let Some(arm) = guarded_arm_entered(tcx, body, sample.output).filter(|arm| decided.contains(&arm.branch)
            && !is_macro_expansion(tcx.hir_span(arm.branch)) && !sample.leg.iter().any(|a| a.branch == arm.branch)) { kept.push(arm); }
        if let Some(arm) = committed_binding_arm(tcx, body, facts, at, hir).filter(|arm| {
            // The exit of a loop can continue as the parent leg.
            // Its committed pattern transfer still runs on the
            // selected arm, before the break leaves the match.
            decided.contains(&arm.branch) && (!sample.leg.iter().chain(&kept).any(|a| a.branch == arm.branch)
                || (continuations.contains(arm) && written(arm) && sample.leg.contains(arm) && !kept.contains(arm)))
        }) {
            routes.committed_arms.insert(at, (branch_key(arm.branch), arm.index));
        }
        if !kept.is_empty() { routes.in_arm.insert(index, kept); }
    }
    for (index, sample) in samples.iter().enumerate() {
        if !matches!(sample.boundary, LegBoundary::Cleanup(_)) { continue; }
        // (Only the cleanup of the scopes the exit leaves, inside the
        // loop or block it exits: not a drop after it, on the path the
        // exit continues on, `s = String::from("c")` past an inner loop.)
        let inside = |target: rustc_hir::HirId| point_locations(sample.output).iter()
            .all(|&l| tcx.hir_span(target).source_callsite().contains(body.source_info(l).span.source_callsite()));
        // (Not an arm that goes on as the leg it left, a loop's `break`
        // arm: the code after its exit is that leg's own.)
        let leaving = sample.leg.iter().filter(|arm| !returning_arms.contains(arm) && !continuations.contains(arm))
            .filter_map(|arm| match route_setup.exit_rows_of(tcx, *arm)[..] { [(row, target)] if row < sample.row && inside(target) => Some((depth(arm), row)), _ => None })
            .max();
        if let Some((_, row)) = leaving { routes.exit_rows.insert(index, row); }
    }
    // A terminal of a `break` or `continue` ends only the places declared
    // inside the loop or block it leaves: a place declared outside goes
    // on past it (`let s = loop { … break String::from("done"); };`).
    routes.terminal_targets = terminals.iter().map(|(_, _, point)| {
        let at = *point_locations(*point).first()?;
        let hir = body.location_to_hir_id(at);
        let exit = std::iter::once(hir).chain(tcx.hir_parent_iter(hir).map(|(id, _)| id))
            .find_map(|id| exits.iter().find(|e| e.hir == id))?;
        matches!(exit.kind, ExitKind::Break | ExitKind::Continue).then_some(())?;
        exit.target.map(|t| tcx.hir_span(t).source_callsite())
    }).collect();
    routes.bindings = facts.bindings.locals.keys().copied().collect();
    routes.decl_spans = body.local_decls.iter_enumerated().map(|(l, d)| (l, d.source_info.span.source_callsite())).collect();
    // (geo9b: per continuation, the loops a `break` written in that arm
    // leaves, with the arm's conditional.)
    routes.continuation_spans = continuations.iter().flat_map(|arm| exits.iter()
        .filter(move |e| matches!(e.kind, ExitKind::Break) && e.arm == Some(*arm))
        .filter_map(move |e| Some((*arm, tcx.hir_span(e.target?).source_callsite(), tcx.hir_span(arm.branch).source_callsite())))).collect();
    // The loops and blocks an arm whose written exits are all `break`s
    // or `continue`s leaves: a path the model counts as returning (the
    // code past the target runs straight on to the function's end)
    // still meets the others there.
    for arm in leaving_arms {
        let mut written = exits.iter().filter(|e| e.arm == Some(*arm)).peekable();
        if written.peek().is_none() { continue; }
        let targets: Option<Vec<rustc_span::Span>> = written.map(|e| match e.kind {
            ExitKind::Break | ExitKind::Continue => e.target.map(|t| tcx.hir_span(t).source_callsite()),
            _ => None,
        }).collect();
        if let Some(targets) = targets {
            if exits.iter().filter(|e| e.arm == Some(*arm)).all(|e| matches!(e.kind, ExitKind::Break)) {
                if let Some(end) = targets.iter().map(|t| bctx.line_of(t.shrink_to_hi())).max() { routes.break_ends.insert(leg_label(&[*arm]), end); }
            }
            routes.left_by_break.extend(targets.iter().map(|t| (*t, bctx.line_of(t.shrink_to_hi()))));
            routes.break_targets.insert(leg_label(&[*arm]), targets);
        }
    }
    // Each written exit with the branches it leaves: a `return` or `?`
    // all of them, a `break` or `continue` those inside its target.
    routes.exits = exits.iter().map(|e| {
        let leaves = decided.iter().filter(|b| e.target.is_some_and(|t| t == **b || tcx.hir_parent_iter(**b).any(|(id, _)| id == t)))
            .map(|b| branch_key(*b)).collect();
        (*e, leaves)
    }).collect();
    routes.terminal_exits = terminals.iter().map(|(_, _, point)| {
        let at = *point_locations(*point).first()?;
        let hir = body.location_to_hir_id(at);
        std::iter::once(hir).chain(tcx.hir_parent_iter(hir).map(|(id, _)| id))
            .find_map(|id| exits.iter().position(|e| e.hir == id))
    }).collect();
    routes.runs = runs.clone();
    let endless_loop_arm = |arm: SourceArm, entries: &[SegmentPoint], arm_exits: &[SegmentPoint]| -> bool {
        if loop_branches.contains(&arm.branch) || !arm_exits.is_empty()
            || exits.iter().any(|e| e.arm == Some(arm))
        {
            return false;
        }
        let join_bb = facts.legs.join(arm.branch).map(|j| j.block);
        let starts: Vec<rustc_middle::mir::BasicBlock> = entries.iter().filter_map(|p| match *p {
            SegmentPoint::Edge { to, .. } => runs.contains(&to.block).then_some(to.block),
            SegmentPoint::Before(l) | SegmentPoint::After(l) => runs.contains(&l.block).then_some(l.block),
        }).collect();
        if starts.is_empty() { return false; }
        let mut visited: BTreeSet<rustc_middle::mir::BasicBlock> = BTreeSet::new();
        let mut queue: Vec<rustc_middle::mir::BasicBlock> = starts;
        while let Some(bb) = queue.pop() {
            if !visited.insert(bb) { continue; }
            if Some(bb) == join_bb { return false; }
            let data = &body.basic_blocks[bb];
            if data.is_cleanup { continue; }
            match &data.terminator().kind {
                TerminatorKind::Return | TerminatorKind::Unreachable
                | TerminatorKind::TailCall { .. } | TerminatorKind::Yield { .. }
                | TerminatorKind::CoroutineDrop | TerminatorKind::UnwindResume
                | TerminatorKind::UnwindTerminate(_) => return false,
                TerminatorKind::Call { target: None, .. } => return false,
                TerminatorKind::Call { target: Some(t), .. }
                | TerminatorKind::Goto { target: t }
                | TerminatorKind::Drop { target: t, .. }
                | TerminatorKind::Assert { target: t, .. }
                | TerminatorKind::FalseEdge { real_target: t, .. }
                | TerminatorKind::FalseUnwind { real_target: t, .. } => {
                    if !visited.contains(t) { queue.push(*t); }
                }
                TerminatorKind::SwitchInt { targets, .. } => {
                    for t in targets.all_targets() {
                        if !visited.contains(t) { queue.push(*t); }
                    }
                }
                TerminatorKind::InlineAsm { targets, .. } => {
                    if targets.is_empty() { return false; }
                    for t in targets {
                        if !visited.contains(t) { queue.push(*t); }
                    }
                }
            }
        }
        !visited.is_empty()
    };
    routes.cut_arms = facts.switches.iter().filter_map(|sw| Some(SourceArm { branch: sw.branch?, index: sw.arm? }))
        .filter(|arm| facts.legs.arm(*arm).is_some_and(|a| {
            endless_loop_arm(*arm, &a.entries, &a.exits)
        }))
        .map(|arm| (branch_key(arm.branch), arm.index)).collect();
    // A `while` test's operand can make a temporary and drop it on both
    // edges out of its switch, before the test goes on or leaves the loop
    // (`while label().len() > 0 && n > 0`, MIR `switchInt(..) -> [0: bbF,
    // otherwise: bbT]` with `bbF` and `bbT` each a bare `drop(_5)`):
    // neither drop is loop cleanup (`Routes::operand_drops`).
    for sw in &facts.switches {
        let Some(key) = sw.branch.map(branch_key).filter(|k| routes.while_tests.contains(k)) else { continue };
        let drop_on = |bb: rustc_middle::mir::BasicBlock| match body[bb].terminator().kind {
            TerminatorKind::Drop { place, .. } if body[bb].statements.iter()
                .all(|s| matches!(s.kind, StatementKind::StorageDead(_) | StatementKind::Nop)) => place.as_local(),
            _ => None,
        };
        let Some(local) = drop_on(sw.edge.successor) else { continue };
        if crate::facts::graph::borrow_edges(body[sw.edge.switch.block].terminator()).all(|bb| drop_on(bb) == Some(local)) {
            routes.operand_drops.insert((key, local));
        }
    }
    let loop_heads = for_loop_heads(tcx, &decided);
    routes.loop_heads = decided.iter().filter(|&&branch| loop_heads.contains_key(&branch_key(branch)))
        .filter_map(|&branch| Some((branch_key(branch), for_loop_of(tcx, branch)?))).collect();
    routes.loop_body = loop_heads.clone();
    // A `for` loop's `None` edge, where its iterator runs out, is taken
    // after the last pass: it is drawn on the loop's last line, where
    // the loop ends, not on the head row the desugared `match`'s span
    // names (the ends it carries happen there).
    let mut loop_exits: Vec<(rustc_middle::mir::BasicBlock, usize)> = Vec::new();
    for (index, sample) in samples.iter().enumerate() {
        let SegmentPoint::Edge { from, to } = sample.output else { continue };
        // (The `None` arm's `break` is the edge's target where MIR merged
        // that arm into the loop's exit block, or where the arm keeps a
        // block of its own for the iterator's release. Where the edge
        // leaves from that arm's `goto`, a `break` written in the body
        // goes to the same block: the edge names the loop's exit, #2020.
        // A loop with no such edge draws its exit block as before.)
        let merged = crate::facts::iterator_exhaustion(tcx, body, to).is_some();
        let breaks_out = crate::facts::iterator_exhaustion(tcx, body, from).is_some();
        if !merged && !breaks_out { continue; }
        let end = sample.leg.iter().filter_map(|arm| loop_heads.get(&branch_key(arm.branch))
            .filter(|(end, pass)| *pass != arm.index && *end > sample.row).map(|(end, _)| *end)).max();
        if let Some(end) = end {
            if merged {
                routes.exit_rows.entry(index).or_insert(end);
                routes.exhaustion_samples.insert(index);
            }
            if breaks_out && !loop_exits.contains(&(to.block, end)) { loop_exits.push((to.block, end)); }
        }
    }
    // #2020: the `None` edge goes to the block every `break` of the loop
    // goes to too, its exit. What that block (and the code it
    // dominates) does runs after the loop, but the desugaring spans its
    // first statements (the iterator's `StorageDead`) at the head: drawn
    // there, the state after the loop would be the head's line, through
    // the body ("may have been moved" above a move that breaks). They
    // are drawn at the loop's end, where they run.
    let dominators = body.basic_blocks.dominators();
    for (index, sample) in samples.iter().enumerate() {
        let Some(at) = point_locations(sample.output).first().copied() else { continue };
        let end = loop_exits.iter().filter(|(exit, end)| *end > sample.row && dominators.is_reachable(at.block)
            && dominators.dominates(*exit, at.block)).map(|(_, end)| *end).max();
        if let Some(end) = end {
            routes.exit_rows.entry(index).or_insert(end);
            routes.after_loop.insert(index);
        }
    }
    routes.loops = body_loops(tcx, function.body.expect_local());
    (routes, loop_heads)
}

/// Stage 9b: computes condition fallthroughs, loop-body break routes, diverging calls,
/// never/panic departures, and per-pass loop-local scoping into `routes`.
fn populate_route_cond_falls_and_departures<'a, 'tcx>(
    bctx: &BuildCtx<'a, 'tcx>,
    st: &BuildState<'a, 'tcx>,
    route_setup: &RouteSetup,
    routes: &mut Routes,
) {
    let tcx = bctx.tcx;
    let body = bctx.body;
    let facts = bctx.facts;
    let function = bctx.function;
    let runs = &bctx.scan.runs;
    let drop_records = &st.drop_records;
    let leaving_arms = &route_setup.leaving_arms;
    let exits = &route_setup.exits;
    let def_id = function.body.expect_local();
    routes.cond_falls = cond_falls(tcx, def_id).into_iter().map(|(guard, row, path)| {
        // (A let-chain's or `while`'s loans passed to calls are stated
        // by the walk's notes; only a guard's are read here.)
        let uses = facts.loans.iter().filter(|info| matches!(path, CondPath::Guard(_))
                && info.runs && info.issue.is_some_and(|at| guard.contains(body.source_info(at).span)))
            .filter_map(|info| {
                let lender = info.lender_local?;
                // (A loan of the place itself, not of what it points to.)
                if info.lender.starts_with('*') { return None; }
                // (The call the issued reference is passed to: an
                // argument whose local the issue assigns.)
                let issue = info.issue?;
                let StatementKind::Assign(a) = &body[issue.block].statements.get(issue.statement_index)?.kind else { return None };
                // (A reference stored in a binding, `r = &s` in the guard,
                // outlives the guard: the binding states it.)
                if !a.0.projection.is_empty() || body.local_decls[a.0.local].is_user_variable() { return None; }
                // (Through the copies and reborrows of it MIR makes,
                // `_9 = &(*_8)`, to an argument.)
                let mut into: BTreeSet<Local> = BTreeSet::from([a.0.local]);
                for _ in 0..4 {
                    let before = into.len();
                    for d in body.basic_blocks.iter() {
                        for st in &d.statements {
                            let StatementKind::Assign(b) = &st.kind else { continue };
                            let from = match &b.1 {
                                Rvalue::Use(rustc_middle::mir::Operand::Copy(p) | rustc_middle::mir::Operand::Move(p)) => Some(p.local),
                                Rvalue::Ref(_, _, p) if p.projection.first() == Some(&ProjectionElem::Deref) => Some(p.local),
                                _ => None,
                            };
                            if from.is_some_and(|l| into.contains(&l)) && b.0.projection.is_empty() { into.insert(b.0.local); }
                        }
                    }
                    if into.len() == before { break; }
                }
                if into.iter().any(|l| body.local_decls[*l].is_user_variable()) { return None; }
                let (call_at, receiver) = body.basic_blocks.iter_enumerated().find_map(|(bb, d)| match &d.terminator().kind {
                    TerminatorKind::Call { args, .. } => args.iter().position(|arg| arg.node.place().is_some_and(|p| into.contains(&p.local)))
                        .map(|i| (body.terminator_loc(bb), i == 0)),
                    _ => None,
                })?;
                let TerminatorKind::Call { func, fn_span, destination, .. } = &body[call_at.block].terminator().kind else { return None };
                // (A loan the call's result can keep, `r = first(&v)` in
                // the guard, outlives the guard: its holder states it,
                // not the failed guard. Only loans that end in the guard.)
                if destination.ty(body, tcx).ty.walk().any(|g| g.as_region().is_some()) { return None; }
                let own_call = receiver && occurrence_protocol(tcx, body, call_at) == Some("closure-call");
                let to = if own_call { None } else { Some(callee_name(tcx, func, *fn_span)?) };
                Some(GuardUse { lender, mutable: info.kind == FactBorrowKind::Mut, to })
            }).collect();
        // (The moves and new referents the test's own code makes, by
        // their MIR sites, D82.3.)
        let inside = |ev: &Ev| guard.contains(body.source_info(ev.occurrence.at).span);
        let mut moves = Vec::new();
        let mut repoints = Vec::new();
        // (A test after `at` that can turn out false when it runs: a
        // switch of the test's own code reachable from it, other than one
        // on the variant of a value the test just built, `let Some(z) =
        // Some(k)`, which always matches.)
        let fails_after = |at: rustc_middle::mir::Location| {
            let built = |local: Local| body.basic_blocks.iter().flat_map(|d| &d.statements).any(|st| matches!(&st.kind,
                StatementKind::Assign(a) if a.0.as_local() == Some(local) && matches!(a.1, Rvalue::Aggregate(..))));
            let known = |block: rustc_middle::mir::BasicBlock| match &body[block].terminator().kind {
                TerminatorKind::SwitchInt { discr, .. } => discr.place().and_then(|d| body[block].statements.iter().rev().find_map(|st| match &st.kind {
                    StatementKind::Assign(a) if a.0 == d => match &a.1 { Rvalue::Discriminant(p) => Some(p.projection.is_empty() && built(p.local)), _ => Some(false) },
                    _ => None,
                })).unwrap_or(false),
                _ => true,
            };
            let mut seen = BTreeSet::new();
            let mut todo = vec![at.block];
            while let Some(block) = todo.pop() {
                if !seen.insert(block) || !guard.contains(body.source_info(body.terminator_loc(block)).span) && block != at.block { continue; }
                if matches!(body[block].terminator().kind, TerminatorKind::SwitchInt { .. }) && !known(block) { return true; }
                todo.extend(crate::facts::graph::borrow_edges(body[block].terminator()));
            }
            false
        };
        for ev in facts.rows.iter().flat_map(|r| &r.facts).filter(|ev| inside(ev)) {
            match &ev.fact {
                Fact::Move { path, to, in_macro: None } if !moves.contains(&(path.clone(), to.clone())) && fails_after(ev.occurrence.at) =>
                    moves.push((path.clone(), to.clone())),
                Fact::Repoint { holder, new, .. } if !repoints.iter().any(|(h, _, _): &(String, Option<String>, BTreeSet<usize>)| h == holder) => {
                    let span = body.source_info(ev.occurrence.at).span;
                    let lenders = facts.loans.iter().filter(|l| new.contains(&l.loan)).filter_map(|l| l.lender_local).map(|l| l.as_usize()).collect();
                    repoints.push((holder.clone(), assigned_expr(tcx, def_id, guard, span), lenders));
                }
                _ => {}
            }
        }
        CondFall { path, fail_row: row, uses, moves, repoints }
    }).collect();
    // geoM (M1): an arm of a loop's test (a `for`'s or `while`'s body)
    // whose written exits are all `break`s: its path goes on past the
    // loop it leaves too, where the loop's exits meet.
    {
        let mut arms: Vec<SourceArm> = exits.iter().filter_map(|e| e.arm).collect();
        arms.sort_by_key(|a| (a.branch.local_id.as_usize(), a.index));
        arms.dedup();
        for arm in arms {
            let written: Vec<&HirExit> = exits.iter().filter(|e| e.arm == Some(arm)).collect();
            // (And one whose written exits are all `continue`s: its pass is
            // over where the loop it goes round ends.)
            let round = written.iter().all(|e| matches!(e.kind, ExitKind::Continue));
            if written.is_empty() || !round && (leaving_arms.contains(&arm) || !written.iter().all(|e| matches!(e.kind, ExitKind::Break))) { continue; }
            let Some(targets) = written.iter().map(|e| e.target.map(|t| tcx.hir_span(t).source_callsite())).collect::<Option<Vec<_>>>() else { continue };
            // (Out of loops: a labelled block's are above, but for one that
            // leaves a loop too.)
            if !targets.iter().all(|t| routes.loops.iter().any(|lp| lp.span == *t) || crate::text_oracle::v2::enabled() && arm_block_target(tcx, arm).is_some_and(|b| b.source_callsite() == *t)) { continue; }
            if let Some(end) = targets.iter().map(|t| bctx.line_of(t.shrink_to_hi())).max() {
                if round { routes.round_ends.insert(leg_label(&[arm]), end); } else { routes.break_ends.entry(leg_label(&[arm])).or_insert(end); }
            }
        }
    }
    routes.diverging = body.basic_blocks.iter_enumerated().filter(|(b, data)| !data.is_cleanup && runs.contains(b))
        .filter_map(|(bb, data)| match &data.terminator().kind {
            TerminatorKind::Call { target: None, func, fn_span, .. } =>
                Some((bctx.line_of(data.terminator().source_info.span), written_call(tcx, func, *fn_span),
                    body.terminator_loc(bb), starts_panic(tcx, func))),
            _ => None,
        }).collect();
    // rgap2 (D29, #1553): a call to a `-> !` function that isn't a
    // panic entry point (`fail()`, `quit(1)`, `spin()`, `app.die()`,
    // `process::exit`) ends its path there too, whether it unwinds, ends
    // the program or never ends. The places that still hold something to
    // drop there depart: what its cleanup drops if it can unwind (its
    // unwind drop records), or what that cleanup would drop if it can't
    // (`BodyFacts::never_return_drops`). (Not a place MIR knows holds
    // nothing to drop on that path: `o` of `let Some(x) = o else { … }`
    // is `None` there.) Its mark (`never_returns`) says what happens.
    routes.never_departures = routes.diverging.iter()
        .filter(|(_, _, _, panics)| !*panics)
        .flat_map(|&(_, _, at, _)| drop_records.iter().filter(move |d| d.route == DropRoute::Unwind && d.id.occurrence.exit == Some(at)
            && d.how != DropHow::NothingToDrop && !d.temporary).map(move |d| (at, d.place.local))
            .chain(facts.never_return_drops.iter().filter(move |(l, _)| *l == at).copied()))
        .collect();
    routes.never_on_shared_row = routes.diverging.iter()
        .filter(|(_, _, at, panics)| !*panics && panic_decided_on_its_row(tcx, body, at.block).is_some()).map(|d| d.2).collect();
    routes.panic_departures = routes.diverging.iter()
        .filter(|(_, _, at, panics)| *panics && panic_decided_on_its_row(tcx, body, at.block).is_none())
        .flat_map(|&(_, _, at, _)| drop_records.iter().filter(move |d| d.route == DropRoute::Unwind && d.id.occurrence.exit == Some(at)
            && d.how != DropHow::NothingToDrop && !d.temporary).map(move |d| (at, d.place.local)))
        .collect();
    {
        // (A back edge: an edge into a block that dominates its source.
        // It belongs to the loop whose written span holds the latch.)
        let doms = body.basic_blocks.dominators();
        // (MIR spans a loop's back edge with the loop expression; a
        // `continue`'s with its own, but its target is the loop's head,
        // whose `FalseUnwind` MIR spans with the loop expression.)
        let latches: Vec<(rustc_span::Span, rustc_span::Span, rustc_middle::mir::BasicBlock)> = body.basic_blocks.iter_enumerated()
            .filter(|(from, data)| runs.contains(from) && !data.is_cleanup)
            .filter_map(|(from, data)| crate::facts::graph::borrow_edges(data.terminator()).find(|to| runs.contains(to) && doms.dominates(*to, from))
                .map(|to| (data.terminator().source_info.span.source_callsite(), body[to].terminator().source_info.span.source_callsite(), to)))
            .collect();
        for lp in &mut routes.loops {
            let mut heads = latches.iter().filter(|(span, head_span, _)| *span == lp.span || *head_span == lp.span).map(|(_, _, head)| *head);
            lp.head_at = heads.next().map(|head| head.start_location());
            lp.goes_round = lp.head_at.is_some();
            // (A `loop` gets past its end only if a block of it that
            // runs jumps out of it: its natural loop, the head and the
            // blocks that reach a back edge without passing the head,
            // has a running successor outside. One whose `break` no
            // path reaches, after `if true { continue; }`, never ends.
            // A loop with a `return` too keeps the written answer:
            // that exit leaves it as well.)
            if lp.bare && lp.ends && !lp.returns {
                if let Some(head) = lp.head_at.map(|at| at.block) {
                    let running = |b: &rustc_middle::mir::BasicBlock| runs.contains(b) && !body.basic_blocks[*b].is_cleanup;
                    let preds = crate::facts::graph::Inputs(body);
                    let mut in_loop: BTreeSet<rustc_middle::mir::BasicBlock> = BTreeSet::from([head]);
                    let mut stack: Vec<rustc_middle::mir::BasicBlock> = preds[head].iter().copied()
                        .filter(|b| running(b) && doms.dominates(head, *b)).collect();
                    while let Some(b) = stack.pop() {
                        if !in_loop.insert(b) { continue; }
                        stack.extend(preds[b].iter().copied().filter(|p| running(p) && !in_loop.contains(p)));
                    }
                    lp.ends = in_loop.iter().any(|b| crate::facts::graph::borrow_edges(body.basic_blocks[*b].terminator()).any(|s| running(&s) && !in_loop.contains(&s)));
                }
            }
        }
    }
    // D31 (b): a binding goes out of scope at the end of every pass
    // when its `StorageDead` is followed, to the loop's back edge, by
    // nothing but other scope ends (so the pass ends there), and its
    // `StorageLive` is on every path to that back edge (not in a branch
    // or a nested block that only some passes enter). (Not a `Drop` of
    // a place: that may be an assignment's drop of the old value, and
    // a parameter has no `StorageDead`.)
    {
        use rustc_middle::mir::{BasicBlock, StatementKind as Sk};
        let doms = body.basic_blocks.dominators();
        let mut lives: BTreeMap<Local, Vec<BasicBlock>> = BTreeMap::new();
        for (bb, data) in body.basic_blocks.iter_enumerated() {
            for st in &data.statements {
                if let Sk::StorageLive(l) = st.kind { lives.entry(l).or_default().push(bb); }
            }
        }
        // (A scope end, or the unit a block hands its enclosing block.)
        let trivial = |stmts: &[rustc_middle::mir::Statement<'tcx>]| stmts.iter().all(|st| match &st.kind {
            Sk::StorageDead(_) | Sk::Nop => true,
            Sk::Assign(b) => matches!(&b.1, Rvalue::Use(rustc_middle::mir::Operand::Constant(c)) if c.const_.ty().is_unit()),
            _ => false,
        });
        let mut deads: BTreeMap<Location, (Local, bool)> = BTreeMap::new();
        for (dead_bb, data) in body.basic_blocks.iter_enumerated().filter(|(b, d)| runs.contains(b) && !d.is_cleanup) {
            for (at, st) in data.statements.iter().enumerate() {
                let Sk::StorageDead(l) = st.kind else { continue };
                if !routes.bindings.contains(&l) { continue; }
                let Some(live) = lives.get(&l) else { continue };
                // (Walk to the back edge, through scope ends only.)
                let mut ends: Vec<(BasicBlock, BasicBlock)> = Vec::new();
                let mut seen: BTreeSet<BasicBlock> = BTreeSet::new();
                let mut stack = vec![dead_bb];
                let mut ok = trivial(&data.statements[at + 1..]);
                while ok {
                    let Some(bb) = stack.pop() else { break };
                    let blk = &body.basic_blocks[bb];
                    if bb != dead_bb && !trivial(&blk.statements) { ok = false; break; }
                    let next = match &blk.terminator().kind {
                        TerminatorKind::Goto { target } => *target,
                        TerminatorKind::Drop { target, .. } => *target,
                        TerminatorKind::FalseEdge { real_target, .. } | TerminatorKind::FalseUnwind { real_target, .. } => *real_target,
                        _ => { ok = false; break; }
                    };
                    if doms.dominates(next, bb) { ends.push((bb, next)); }
                    else if body.basic_blocks[next].is_cleanup || !seen.insert(next) { continue; }
                    else { stack.push(next); }
                }
                // (r57k4 C1983: the back edge reached is of a loop this
                // storage end is in, its head dominating it: not a loop
                // the code after a block runs into, `{ let _bomb = Bomb; }
                // loop {}`.)
                let ends_pass = ok && !ends.is_empty() && live.iter().all(|lb| ends.iter().all(|(e, _)| doms.dominates(*lb, *e)))
                    && ends.iter().all(|(_, head)| doms.dominates(*head, dead_bb));
                deads.insert(Location { block: dead_bb, statement_index: at }, (l, ends_pass));
                if ends_pass {
                    // (Each local's pass is judged once, at its first
                    // pass-ending storage end.)
                    if !routes.pass_locals.insert(l) { continue; }
                    // D33: does every pass create l? A pass ends at a back
                    // edge of the loop's head, or leaves the loop through
                    // a written exit; one that gets there without passing
                    // l's `StorageLive` never had l.
                    let created = |b: BasicBlock| live.iter().all(|lb| doms.dominates(*lb, b));
                    let heads: BTreeSet<BasicBlock> = ends.iter().map(|(_, h)| *h).collect();
                    let partial = heads.iter().any(|&head| {
                        let real = |b: BasicBlock| runs.contains(&b) && !body.basic_blocks[b].is_cleanup;
                        let sources: Vec<BasicBlock> = body.basic_blocks.iter_enumerated()
                            .filter(|(b, d)| real(*b) && doms.dominates(head, *b) && crate::facts::graph::borrow_edges(d.terminator()).any(|s| s == head))
                            .map(|(b, _)| b).collect();
                        // (A written exit inside this loop that leaves the pass:
                        // a `return`, a `?`, or a `break`/`continue` of this
                        // loop or an enclosing one, never an inner loop's or
                        // a labeled block's. Its blocks are those whose MIR
                        // source spans lie in the exit expression. The
                        // `break` a `while` or `for` head desugars to isn't
                        // written: running out of items ends no pass.)
                        let lp = routes.loops.iter().find(|lp| lp.head_at.map(|at| at.block) == Some(head));
                        let in_exit = |b: BasicBlock, site: rustc_span::Span| {
                            let data = &body.basic_blocks[b];
                            data.statements.iter().map(|st| st.source_info.span).chain(std::iter::once(data.terminator().source_info.span))
                                .any(|sp| site.contains(sp.source_callsite().with_parent(None)))
                        };
                        let leaves_by_exit = lp.is_some_and(|lp| routes.exits.iter().any(|(e, _)| {
                            let leaves = match e.kind {
                                ExitKind::Return | ExitKind::Try | ExitKind::Diverge => true,
                                ExitKind::Break | ExitKind::Continue => e.target
                                    .is_some_and(|t| tcx.hir_span(t).source_callsite().with_parent(None).contains(lp.span.with_parent(None))),
                            };
                            leaves && lp.body_span.with_parent(None).contains(e.site)
                                && body.basic_blocks.indices().any(|b| real(b) && doms.dominates(head, b) && in_exit(b, e.site) && !created(b))
                        }));
                        leaves_by_exit || sources.iter().any(|b| !created(*b))
                    });
                    if partial { routes.pass_locals_partial.insert(l); }
                }
            }
        }
        // txfix2: each location that falls through (no branch, no call)
        // to a binding's judged storage end gets that end's verdict for
        // that binding: a scope end's `Drop` before its `StorageDead`.
        for (bb, data) in body.basic_blocks.iter_enumerated().filter(|(b, d)| runs.contains(b) && !d.is_cleanup) {
            for idx in 0..=data.statements.len() {
                let (mut block, mut from) = (bb, idx);
                let mut seen: BTreeSet<BasicBlock> = BTreeSet::new();
                loop {
                    let blk = &body.basic_blocks[block];
                    for at in from..blk.statements.len() {
                        if let Some(&(l, ends)) = deads.get(&Location { block, statement_index: at }) {
                            routes.pass_deads.entry((Location { block: bb, statement_index: idx }, l)).or_insert(ends);
                        }
                    }
                    let next = match &blk.terminator().kind {
                        TerminatorKind::Goto { target } | TerminatorKind::Drop { target, .. } => *target,
                        TerminatorKind::FalseEdge { real_target, .. } | TerminatorKind::FalseUnwind { real_target, .. } => *real_target,
                        _ => break,
                    };
                    if body.basic_blocks[next].is_cleanup || !seen.insert(next) || seen.len() > 16 { break; }
                    (block, from) = (next, 0);
                }
            }
        }
    }
}

/// Stage 10 output: RPO block index map, merged short-circuit targets, dead points,
/// branch nesting/arm/end rows, switch regions, exit paths, and branch row bounds.
struct RegionGeometry {
    rpo: Vec<usize>,
    targets: Vec<(rustc_middle::mir::Location, usize, Vec<SourceArm>, Vec<SegmentPoint>)>,
    dead_points: Vec<(usize, SegmentPoint)>,
    nesting: Vec<(rustc_hir::HirId, usize)>,
    arm_rows: Vec<(SourceArm, usize)>,
    end_rows: Vec<(rustc_hir::HirId, usize)>,
    regions: Vec<(rustc_hir::HirId, rustc_middle::mir::BasicBlock, rustc_middle::mir::Location)>,
    open_regions: Vec<(rustc_hir::HirId, rustc_middle::mir::BasicBlock)>,
    exit_paths: BTreeMap<usize, SourceArm>,
    branch_rows: BTreeMap<BranchId, (Option<usize>, Option<usize>)>,
}

/// Checks whether MIR location `at` lies at or after `join` under `dominators`.
fn after_join_loc(
    dominators: &rustc_data_structures::graph::dominators::Dominators<rustc_middle::mir::BasicBlock>,
    at: rustc_middle::mir::Location,
    join: rustc_middle::mir::Location,
) -> bool {
    if at.block == join.block { at.statement_index >= join.statement_index }
    else { dominators.dominates(join.block, at.block) }
}

/// Stage 10a: computes reverse-postorder indices, short-circuit merge targets, dead
/// row points, branch nesting depths, arm/end rows, and closed/open switch regions.
fn collect_rpo_merges_dead_and_regions<'a, 'tcx>(
    bctx: &BuildCtx<'a, 'tcx>,
    route_setup: &RouteSetup,
    routes: &mut Routes,
) -> RegionGeometry {
    let tcx = bctx.tcx;
    let body = bctx.body;
    let facts = bctx.facts;
    let samples = &bctx.prep.samples[..];
    let fork_rows = &route_setup.fork_rows[..];
    let targets = &route_setup.targets;
    // Each block's position in reverse postorder (MIR order within a row).
    let mut rpo = vec![usize::MAX; body.basic_blocks.len()];
    for (position, block) in body.basic_blocks.reverse_postorder().iter().enumerate() {
        rpo[block.index()] = position;
    }
    // A branch's join location, and whether a location runs after it
    // (the join dominates it): where a leg's joined state begins.
    // Short-circuit merges (`a && b`, `a || b` the facts don't draw as
    // branches): the left operand's switch and the first block both of
    // its successors reach. When they meet on the switch's own row, the
    // row ends in the merged state of the incoming edges.
    let mut short_merges: Vec<(rustc_middle::mir::Location, usize, Vec<SourceArm>, Vec<SegmentPoint>)> = Vec::new();
    for (block, data) in body.basic_blocks.iter_enumerated() {
        if data.is_cleanup { continue; }
        let TerminatorKind::SwitchInt { .. } = data.terminator().kind else { continue };
        let at = body.terminator_loc(block);
        let dbg = debug().model_dump.is_some();
        if facts.switches.iter().any(|s| s.edge.switch == at && s.branch.is_some()) { continue; }
        let hir = body.location_to_hir_id(at);
        let short = std::iter::once((hir, tcx.hir_node(hir))).chain(tcx.hir_parent_iter(hir)).take(4).find_map(|(_, node)| match node {
            rustc_hir::Node::Expr(e) if matches!(e.kind, rustc_hir::ExprKind::Binary(op, _, _)
                if matches!(op.node, rustc_hir::BinOpKind::And | rustc_hir::BinOpKind::Or)) => Some(e.span),
            _ => None,
        });
        if dbg { eprintln!("DUMP short {at:?} op {short:?}"); }
        let Some(span) = short.filter(|span| !span.from_expansion()) else { continue };
        let reach = |from: rustc_middle::mir::BasicBlock| {
            let (mut seen, mut queue) = (Vec::new(), vec![from]);
            while let Some(b) = queue.pop() {
                if seen.contains(&b) || body.basic_blocks[b].is_cleanup { continue; }
                seen.push(b);
                queue.extend(crate::facts::graph::borrow_edges(body.basic_blocks[b].terminator()));
            }
            seen
        };
        let succ: Vec<_> = crate::facts::graph::borrow_edges(data.terminator()).collect();
        let [a, b] = succ.as_slice() else { if dbg { eprintln!("DUMP short {at:?}: {} successors", succ.len()); } continue };
        let (ra, rb) = (reach(*a), reach(*b));
        let Some(&join) = ra.iter().filter(|x| rb.contains(x)).min_by_key(|x| rpo[x.index()]) else { if dbg { eprintln!("DUMP short {at:?}: no join"); } continue };
        // (Drawn where the operator expression ends.)
        let end_row = tcx.end_row_of(span).0;
        // (Only where the operands meet within the expression: in an
        // `if` or `while` condition they meet after the whole branch.)
        let join_data = &body.basic_blocks[join];
        let join_row = join_data.statements.first().map_or(join_data.terminator().source_info.span, |st| st.source_info.span);
        if join_row.from_expansion() || bctx.line_of(join_row) > end_row {
            if dbg { eprintln!("DUMP short {at:?}: join row {} past {end_row}", bctx.line_of(join_row)); }
            continue;
        }
        // Each incoming path's last sampled point: in the join's
        // predecessor, or up its chain of single predecessors.
        let preds = crate::facts::graph::Inputs(body);
        let last_in = |b: rustc_middle::mir::BasicBlock| samples.iter()
            .filter_map(|s| point_locations(s.output).last().copied().filter(|l| l.block == b).map(|l| (l.statement_index, s.output)))
            .max_by_key(|(i, _)| *i).map(|(_, p)| p);
        let incoming: Vec<SegmentPoint> = preds[join].iter().filter(|p| !body.basic_blocks[**p].is_cleanup).filter_map(|&p| {
            let (mut b, mut seen) = (p, BTreeSet::from([p]));
            loop {
                if let Some(point) = last_in(b) { return Some(point); }
                match &preds[b] { [only] if seen.insert(*only) => b = *only, _ => return None }
            }
        }).collect();
        // (The leg that runs the switch's block, or the join's.)
        // (The shortest: the leg that goes on past the expression.)
        let in_block = |b: rustc_middle::mir::BasicBlock| samples.iter()
            .filter(|s| point_locations(s.output).iter().chain(point_locations(s.input).iter()).any(|l| l.block == b))
            .map(|s| s.leg.clone()).min_by_key(Vec::len);
        let Some(leg) = in_block(join).or_else(|| in_block(block)) else {
            if dbg { eprintln!("DUMP short {at:?}: no leg"); }
            continue
        };
        if dbg { eprintln!("DUMP short merge {at:?} join {join:?} row {end_row} incoming {incoming:?}"); }
        short_merges.push((join.start_location(), end_row, leg, incoming));
    }
    let targets: Vec<_> = targets.iter().cloned().chain(short_merges).collect();
    // Rows whose code never runs (`BodyFacts::dead_lines`, the `else` of
    // an irrefutable `if let`): no sample observes them. They show the
    // checked path's state (as the facts' rows do), read after the
    // row's last instruction in MIR order.
    let mut dead_points: Vec<(usize, SegmentPoint)> = Vec::new();
    for &row in &facts.dead_lines {
        if samples.iter().any(|s| s.row == row) { continue; }
        let last = body.basic_blocks.iter_enumerated().filter(|(_, d)| !d.is_cleanup)
            .flat_map(|(block, data)| (0..=data.statements.len()).map(move |i| rustc_middle::mir::Location { block, statement_index: i }))
            .filter(|&at| bctx.line_of(body.source_info(at).span) == row && !body.source_info(at).span.from_expansion())
            .max_by_key(|at| (rpo[at.block.index()], at.statement_index));
        let Some(at) = last else { continue };
        let point = if at.statement_index < body.basic_blocks[at.block].statements.len() { SegmentPoint::After(at) } else { SegmentPoint::Before(at) };
        dead_points.push((row, point));
    }
    // The locals the code of each such row names (it can assign or move
    // them on the checked path).
    for (block, data) in body.basic_blocks.iter_enumerated() {
        if data.is_cleanup { continue; }
        for (i, stmt) in data.statements.iter().enumerate() {
            let row = bctx.line_of(stmt.source_info.span);
            if !dead_points.iter().any(|(r, _)| *r == row) { continue; }
            let mut names = NamedLocals::default();
            rustc_middle::mir::visit::Visitor::visit_statement(&mut names, stmt, rustc_middle::mir::Location { block, statement_index: i });
            routes.dead_row_locals.entry(row).or_default().extend(names.0);
        }
        let row = bctx.line_of(data.terminator().source_info.span);
        if dead_points.iter().any(|(r, _)| *r == row) {
            let mut names = NamedLocals::default();
            rustc_middle::mir::visit::Visitor::visit_terminator(&mut names, data.terminator(), body.terminator_loc(block));
            routes.dead_row_locals.entry(row).or_default().extend(names.0);
        }
    }
    // Each branch's depth in the HIR tree: legs list arms outer first.
    let mut nesting: Vec<(rustc_hir::HirId, usize)> = Vec::new();
    for sample in samples {
        for arm in &sample.leg {
            if !nesting.iter().any(|(b, _)| *b == arm.branch) {
                nesting.push((arm.branch, tcx.hir_parent_iter(arm.branch).count()));
            }
        }
    }
    if crate::text_oracle::v2::enabled() {
        nesting.sort_by_cached_key(|(b, _)| exits::branch_order(tcx, *b));
        for (rank, (_, depth)) in nesting.iter_mut().enumerate() { *depth = rank; }
    }
    // Each arm's entry row (`arm_entry_row`).
    let mut arm_rows: Vec<(SourceArm, usize)> = Vec::new();
    for sample in samples {
        if let LegBoundary::ArmEntry(arm) = sample.boundary {
            if arm_rows.iter().any(|(a, _)| *a == arm) { continue; }
            if let Some(row) = arm_entry_row(tcx, arm) { arm_rows.push((arm, row)); }
        }
    }
    // Each branch expression's last row: where its arms meet in the
    // drawing (the `}` of `let v = if … { … } else { … };`).
    let mut end_rows: Vec<(rustc_hir::HirId, usize)> = Vec::new();
    for (branch, _) in fork_rows {
        if let rustc_hir::Node::Expr(expr) = tcx.hir_node(*branch) {
            if (matches!(expr.kind, rustc_hir::ExprKind::If(..) | rustc_hir::ExprKind::Match(_, _, rustc_hir::MatchSource::Normal))
                || facts.short_circuit_branches.contains(branch))
                && !expr.span.from_expansion()
            {
                end_rows.push((*branch, tcx.end_row_of(expr.span).0));
            }
        }
    }
    // Each branch's region in MIR: its first switch and its join. A
    // sample strictly inside (dominated by the switch's block, not by
    // the join) runs on one of its arms, even when the facts give it the
    // leg the branch left (an arm's exit path before the join).
    let mut regions: Vec<(rustc_hir::HirId, rustc_middle::mir::BasicBlock, rustc_middle::mir::Location)> = Vec::new();
    for switch in &facts.switches {
        let Some(branch) = switch.branch else { continue };
        let Some(join) = facts.legs.join(branch) else { continue };
        if !regions.iter().any(|(b, _, _)| *b == branch) { regions.push((branch, switch.edge.switch.block, join)); }
    }
    // (geo7d: a branch with no join, every arm of which leaves, `match n
    // { 3 => break j, _ => continue }`: its region is what its first
    // switch dominates. Only its bare arm's exit path is read off it
    // below; the others' samples already carry their arms.)
    let mut open_regions: Vec<(rustc_hir::HirId, rustc_middle::mir::BasicBlock)> = Vec::new();
    for switch in &facts.switches {
        let Some(branch) = switch.branch else { continue };
        if facts.legs.join(branch).is_some() || open_regions.iter().any(|(b, _)| *b == branch) { continue; }
        open_regions.push((branch, switch.edge.switch.block));
    }
    RegionGeometry {
        rpo,
        targets,
        dead_points,
        nesting,
        arm_rows,
        end_rows,
        regions,
        open_regions,
        exit_paths: BTreeMap::new(),
        branch_rows: BTreeMap::new(),
    }
}

/// Stage 10b: computes exit-path arm assignments, bare arms, jump-row mappings, and
/// branch fork/join row bounds, updating `routes` and `geom`.
fn compute_exit_paths_and_branch_rows<'a, 'tcx>(
    bctx: &mut BuildCtx<'a, 'tcx>,
    route_setup: &RouteSetup,
    routes: &mut Routes,
    geom: &mut RegionGeometry,
) {
    let tcx = bctx.tcx;
    let body = bctx.body;
    let facts = bctx.facts;
    let samples = &bctx.prep.samples[..];
    let arm_ends = &bctx.prep.arm_ends;
    let arm_jumps = &mut bctx.let_and_jumps.arm_jumps;
    let table = bctx.table;
    let function = bctx.function;
    let jump_targets = &mut bctx.let_and_jumps.jump_targets;
    let fork_rows = &route_setup.fork_rows[..];
    let loop_branches = &route_setup.loop_branches;
    let continuations = &route_setup.continuations;
    let resumes = &route_setup.resumes;
    let nesting = &geom.nesting;
    let end_rows = &geom.end_rows;
    let regions = &geom.regions;
    let open_regions = &geom.open_regions;
    let dominators = body.basic_blocks.dominators();
    let dominates = |a: rustc_middle::mir::BasicBlock, b: rustc_middle::mir::BasicBlock| dominators.dominates(a, b);
    let after_join = |at: rustc_middle::mir::Location, join: rustc_middle::mir::Location| after_join_loc(dominators, at, join);
    // An arm's exit path before the join (its drops and storage ends
    // after the arm's last row): the facts give those samples the leg
    // the branch left. A sample inside the region that only one arm's
    // entries reach runs on that arm.
    let mut exit_paths: BTreeMap<usize, SourceArm> = BTreeMap::new();
    let mut bare_arms: Vec<SourceArm> = Vec::new();
    let all_regions: Vec<(rustc_hir::HirId, rustc_middle::mir::BasicBlock, Option<rustc_middle::mir::Location>)> = regions.iter()
        .map(|&(b, s, j)| (b, s, Some(j))).chain(open_regions.iter().map(|&(b, s)| (b, s, None))).collect();
    for (branch, switch_block, join) in &all_regions {
        let mut entries: Vec<(SourceArm, rustc_middle::mir::BasicBlock)> = Vec::new();
        for sample in samples {
            let LegBoundary::ArmEntry(arm) = sample.boundary else { continue };
            if arm.branch != *branch { continue; }
            if let Some(at) = point_locations(sample.output).last() { entries.push((arm, at.block)); }
        }
        let reach = |from: rustc_middle::mir::BasicBlock, runs: bool| {
            let (mut seen, mut queue) = (BTreeSet::new(), vec![from]);
            while let Some(b) = queue.pop() {
                // (Through the join too: a block every arm reaches, such
                // as the `return` after it, runs on none of them alone.)
                if body.basic_blocks[b].is_cleanup || !seen.insert(b) { continue; }
                if runs { queue.extend(crate::facts::rows::real_successor_blocks(body, b)); }
                else { queue.extend(crate::facts::graph::borrow_edges(body.basic_blocks[b].terminator())); }
            }
            seen
        };
        let reached: Vec<(SourceArm, BTreeSet<rustc_middle::mir::BasicBlock>)> = entries.iter().map(|(arm, b)| (*arm, reach(*b, false))).collect();
        // (vfix14a2, NC6: a pattern test of the branch itself is on an
        // arm's path only where the arm's own path runs to it. A `match`
        // arm's false edge to the next candidate's test never runs: the
        // length test of `[only]`, reached when `[first, .., last]` fails,
        // is reached from `[first, .., last]`'s entry only by that edge,
        // and is not on its path.)
        // (Not a guard's test: a failed guard goes on to the later arms by
        // an edge that runs.)
        let guards: Vec<rustc_span::Span> = match tcx.hir_node(*branch) {
            rustc_hir::Node::Expr(rustc_hir::Expr { kind: rustc_hir::ExprKind::Match(_, arms, _), .. }) =>
                arms.iter().filter_map(|a| a.guard.map(|g| g.span)).collect(),
            _ => Vec::new(),
        };
        let branch_tests: BTreeSet<rustc_middle::mir::BasicBlock> = facts.switches.iter()
            .filter(|s| s.branch == Some(*branch) && !guards.iter().any(|g| g.contains(body.source_info(s.edge.switch).span)))
            .map(|s| s.edge.switch.block).collect();
        let runs_to: Vec<(SourceArm, BTreeSet<rustc_middle::mir::BasicBlock>)> = entries.iter().map(|(arm, b)| (*arm, reach(*b, true))).collect();
        let v2 = crate::text_oracle::v2::enabled();
        let arm_runs_to = |arm: SourceArm, block: &rustc_middle::mir::BasicBlock|
            !v2 && !branch_tests.contains(block) || runs_to.iter().any(|(a, blocks)| *a == arm && blocks.contains(block));
        // (An arm whose body runs no MIR of its own, `Err(_) =>
        // continue`, has no entry sample, and the switch edge into it
        // commits to no arm. When it is the branch's only arm with no
        // entry, the edges that commit to none enter it, up to the
        // branch's other tests and the other arms' entries; a block
        // only that path runs is on it. Its paths are followed on real
        // edges only (a `match` arm's false edge to the next arm's test
        // never runs) and never back through the branch's own switch (a
        // loop's next pass decides the branch again).)
        let arm_count = match tcx.hir_node(*branch) {
            rustc_hir::Node::Expr(e) => match e.kind {
                rustc_hir::ExprKind::Match(_, arms, rustc_hir::MatchSource::Normal) => arms.len(),
                rustc_hir::ExprKind::If(..) => 2,
                _ => 0,
            },
            _ => 0,
        };
        let missing: Vec<usize> = (0..arm_count).filter(|i| !entries.iter().any(|(a, _)| a.index == *i)).collect();
        let mut bare: Option<(SourceArm, Vec<(SourceArm, BTreeSet<rustc_middle::mir::BasicBlock>)>)> = None;
        // (Only an arm that ends in its jump: an empty arm, `[] => {}`,
        // goes on to the join with the others.)
        if let Some(arm) = missing.first().filter(|_| missing.len() == 1).map(|&index| SourceArm { branch: *branch, index })
            .filter(|arm| arm_jump_row(tcx, *arm).is_some()) {
            let tests: BTreeSet<rustc_middle::mir::BasicBlock> = facts.switches.iter().filter(|s| s.branch == Some(*branch))
                .map(|s| s.edge.switch.block).collect();
            let real_reach = |from: rustc_middle::mir::BasicBlock, stop: &BTreeSet<rustc_middle::mir::BasicBlock>| {
                let (mut seen, mut queue) = (BTreeSet::new(), vec![from]);
                while let Some(b) = queue.pop() {
                    if body.basic_blocks[b].is_cleanup || b == *switch_block || stop.contains(&b) || !seen.insert(b) { continue; }
                    queue.extend(crate::facts::rows::real_successor_blocks(body, b));
                }
                seen
            };
            let mut real: Vec<_> = entries.iter().map(|(a, b)| (*a, real_reach(*b, &BTreeSet::new()))).collect();
            let stop: BTreeSet<_> = tests.iter().copied().chain(entries.iter().map(|(_, b)| *b)).collect();
            for switch in facts.switches.iter().filter(|s| s.branch == Some(*branch) && s.arm.is_none()) {
                if stop.contains(&switch.edge.successor) { continue; }
                real.push((arm, real_reach(switch.edge.successor, &stop)));
            }
            bare = Some((arm, real));
        }
        // (The second test of `if a || b`, on a row of its own: where `a`
        // holds, the path is in the body. What runs from there on is on the
        // other arm's side, as `b` of `a && b` is on the first's.)
        let fork = fork_rows.iter().find(|(b, _)| b == branch).map(|&(_, row)| row);
        let not_taken = |block: rustc_middle::mir::BasicBlock| {
            if !matches!(tcx.hir_node(*branch), rustc_hir::Node::Expr(e) if matches!(e.kind, rustc_hir::ExprKind::If(..))) { return None; }
            let tests = || facts.switches.iter().filter(|s| s.branch == Some(*branch));
            let goes_on = |from: rustc_middle::mir::BasicBlock, to: rustc_middle::mir::BasicBlock| {
                let (mut seen, mut queue) = (BTreeSet::from([*switch_block]), vec![from]);
                while let Some(b) = queue.pop() {
                    if b == to { return true; }
                    if seen.insert(b) { queue.extend(crate::facts::rows::real_successor_blocks(body, b)); }
                }
                false
            };
            let chosen = |s: &&crate::facts::SwitchExit| Some((geom.rpo[s.edge.switch.block.index()], s.arm?));
            // (Past the last test the arms have been chosen. The first one is
            // ahead again only in the next pass of a loop.)
            let ahead: BTreeSet<_> = tests().filter(|s| s.edge.switch.block != *switch_block && goes_on(block, s.edge.switch.block)).filter_map(|s| chosen(&s)).collect();
            if ahead.is_empty() { return None; }
            // The arm the last test before it can choose, `b` of
            // `a || b && c` for `c`; or else the next test, `b` of
            // `(a || b) && c` for itself.
            let before = tests().filter(|s| s.edge.switch.block != block && tests().any(|o| o.edge.switch == s.edge.switch && o.arm.is_none()
                && goes_on(o.edge.successor, block))).filter_map(|s| chosen(&s)).max();
            let (_, last) = before.or_else(|| ahead.first().copied())?;
            (last < 2).then_some(SourceArm { branch: *branch, index: 1 - last })
        };
        for (index, sample) in samples.iter().enumerate() {
            if sample.leg.iter().any(|a| a.branch == *branch) { continue; }
            let Some(at) = point_locations(sample.output).first().copied() else { continue };
            if !dominates(*switch_block, at.block) || join.is_some_and(|j| after_join(at, j)) || at.block == *switch_block { continue; }
            if let Some((arm, real)) = &bare {
                if only_reaching(real, &at.block) == Some(*arm) {
                    exit_paths.insert(index, *arm);
                    if !bare_arms.contains(arm) { bare_arms.push(*arm); }
                    continue;
                }
            }
            if join.is_none() { continue; }
            match only_reaching(&reached, &at.block) {
                Some(arm) if arm_runs_to(arm, &at.block) => { exit_paths.insert(index, arm); }
                Some(_) if branch_tests.contains(&at.block) => { routes.arm_tests.insert(at, branch_key(*branch)); }
                // (Nor is a later arm's pattern or guard on the path of an
                // arm that leads there by false edges only: `None => ..`
                // before `Some(n) if key == n.key`. The guard's own arm
                // names its lane, `Routes::in_arm`.)
                Some(arm) if crate::facts::control::guarded_arm_attempt(tcx, body.location_to_hir_id(at), body.source_info(at).span)
                    .is_some_and(|attempt| attempt.branch == *branch && attempt.index > arm.index) => {}
                Some(arm) => { exit_paths.insert(index, arm); }
                None => if crate::text_oracle::v2::enabled() && fork.is_some_and(|row| sample.row > row) {
                    if let Some(arm) = not_taken(at.block) { exit_paths.insert(index, arm); }
                }
            }
        }
    }
    // (A bare arm's path ends with its jump, `continue`, too.)
    for arm in &bare_arms {
        if arm_jumps.iter().any(|(a, _)| a == arm) { continue; }
        if let Some((row, target)) = arm_jump_row(tcx, *arm) {
            arm_jumps.push((*arm, row));
            jump_targets.push((*arm, target));
        }
    }
    // What runs on an arm's leg after the `break` or `continue` the arm
    // ends with, inside the loop or block it leaves, is that path's way
    // out: its drops and storage ends, which carry the closing braces of
    // the scopes they end, and the jump, which has no span of its own. It
    // runs as the path leaves, on the jump's row (sample -> row). Drawn
    // there, the arm's leg ends where its path leaves. (Code after the
    // loop a `break` leaves runs on its own rows.)
    for (index, sample) in samples.iter().enumerate() {
        let leg = canonical_sample_leg(sample, index, &continuations, &resumes, &exit_paths, &nesting, &after_join, &routes.in_arm);
        // (The arm a condition's later test is drawn on.)
        if let (LegBoundary::Row(_), Some(at)) = (sample.boundary, point_locations(sample.input).first()) {
            for arm in &leg {
                if facts.switches.iter().any(|s| s.branch == Some(arm.branch) && s.edge.switch.block == at.block) {
                    routes.test_sides.insert(body.terminator_loc(at.block), arm.index);
                }
            }
        }
        let Some(arm) = leg.last() else { continue };
        let Some(&(_, row)) = arm_jumps.iter().find(|(a, _)| a == arm) else { continue };
        let Some(&(_, target)) = jump_targets.iter().find(|(a, _)| a == arm) else { continue };
        let Some(at) = point_locations(sample.output).first().copied() else { continue };
        let span = body.source_info(at).span;
        if row < sample.row && (span.is_dummy() || target.contains(span.source_callsite())) {
            routes.exit_rows.entry(index).or_insert(row);
        }
    }
    // (The same for a drop the facts run only on one `break`'s or
    // `continue`'s way out (`Drop.early_exit`, its exit's row) on a leg
    // no arm of which ends in that jump, `while let (x, _) | (_, x) = u
    // { ..; break; }`: the value is dropped as the path leaves, so the
    // line ends there, not at the closing brace the drop is spanned at.)
    let early_drops: BTreeMap<rustc_middle::mir::Location, usize> = facts.rows.iter().flat_map(|r| &r.facts)
        .filter_map(|e| match &e.fact { Fact::Drop { early_exit: Some(row), at_reassign: false, .. } => Some((e.occurrence.at, *row)), _ => None }).collect();
    // (Only a `break`'s or `continue`'s: a `return`'s or `?`'s path
    // leaves the function, and its rows are its own.)
    // (And only a drop inside the loop or block the jump leaves, a
    // local of its body: a function local the `break` passes on to the
    // closing brace is dropped there, D47.1.)
    let mut jump_rows: BTreeMap<usize, Vec<rustc_span::Span>> = BTreeMap::new();
    for (x, _) in routes.exits.iter().filter(|(x, _)| matches!(x.kind, ExitKind::Break | ExitKind::Continue)) {
        if let Some(target) = x.target { jump_rows.entry(x.at.0).or_default().push(tcx.hir_span(target)); }
    }
    for (index, sample) in samples.iter().enumerate() {
        let Some(at) = point_locations(sample.output).first().copied() else { continue };
        let span = body.source_info(at).span.source_callsite();
        let Some(&row) = early_drops.get(&at).filter(|&&row| row < sample.row
            && jump_rows.get(&row).is_some_and(|targets| targets.iter().any(|t| t.contains(span)))) else { continue };
        // (Only where no other path ends the same value on the rows in
        // between: a `continue` arm's drop of it on the closing brace
        // keeps them.)
        let ends_local = |l: rustc_middle::mir::Location| -> Option<Local> {
            let data = &body.basic_blocks[l.block];
            match data.statements.get(l.statement_index) {
                Some(st) => match st.kind { StatementKind::StorageDead(local) => Some(local), _ => None },
                None => match &data.terminator().kind { TerminatorKind::Drop { place, .. } => Some(place.local), _ => None },
            }
        };
        let Some(local) = ends_local(at) else { continue };
        let others = samples.iter().any(|o| o.row > row && o.row <= sample.row
            && point_locations(o.output).first().is_some_and(|l| dominators.is_reachable(at.block) && dominators.is_reachable(l.block)
                && !dominators.dominates(at.block, l.block) && ends_local(*l) == Some(local)));
        if !others { routes.exit_rows.entry(index).or_insert(row); }
    }
    // Branch rows for the renderer (see `BodyModel::branch_rows`).
    let mut branch_rows: BTreeMap<BranchId, (Option<usize>, Option<usize>)> = BTreeMap::new();
    for (branch, fork) in fork_rows {
        let resumed_exit = resumes.iter().find(|(arm, _)| arm.branch == *branch).and_then(|(arm, _)| samples.iter()
            .filter(|s| s.boundary == LegBoundary::ArmExit(*arm)).map(|s| s.row).max());
        // (On the rows the samples are drawn: an arm's way out through
        // its `break` or `continue` is on the jump's row. A branch whose
        // every arm leaves that way has nothing to join.)
        let arms: Vec<SourceArm> = samples.iter().flat_map(|s| s.leg.iter().copied()).filter(|a| a.branch == *branch).collect();
        let all_jump = !arms.is_empty() && arms.iter().all(|a| arm_jumps.iter().any(|(j, _)| j == a));
        let loop_end = (loop_branches.contains(branch) && !all_jump).then(|| samples.iter().enumerate()
            .filter(|(_, s)| s.leg.iter().any(|a| a.branch == *branch && !continuations.contains(a)))
            .map(|(i, s)| routes.exit_rows.get(&i).copied().unwrap_or(s.row)).max()).flatten();
        // (Only where MIR has a join: when every arm returns, nothing joins.
        let end = end_rows.iter().find(|(b, _)| b == branch).map(|(_, end)| *end).filter(|_| facts.legs.join(*branch).is_some()
            // (Or an arm goes on without a jump.)
            || crate::text_oracle::v2::enabled() && resumes.iter().any(|(arm, _)| arm.branch == *branch) && !is_macro_expansion(tcx.hir_span(*branch)));
        // Arms in a loop's body that come together again meet at the end of
        // their own expression, as they do outside a loop. (Where one arm
        // alone goes on, the code after the join is still on its leg: its
        // lane runs to the loop's end.)
        let one_goes_on = |end: usize, at: rustc_middle::mir::Location| samples.iter().any(|s| s.row > end
            && s.leg.iter().any(|a| a.branch == *branch)
            && point_locations(s.output).iter().any(|l| dominators.dominates(at.block, l.block)));
        let meets = end.filter(|&end| crate::text_oracle::v2::enabled() && loop_branches.contains(branch)
            && !facts.legs.join(*branch).is_some_and(|at| one_goes_on(end, at)));
        let join = table.join_row(function.body, *branch).or(resumed_exit).or(meets).or(loop_end).or(end)
            .map(|join| join_below_arms(*branch, join, &arm_ends, &end_rows));
        // (A `for` loop that runs out of items goes on past that loop's own
        // last row: not past its body's `break`, nor past an outer loop a
        // `continue 'outer` in it goes round.)
        let runs_out = routes.loop_body.get(&branch_key(*branch)).map(|(end, _)| *end).filter(|_| crate::text_oracle::v2::enabled());
        let join = join.map(|join| runs_out.unwrap_or(join));
        branch_rows.insert(crate::facts::draw_model::branch_key(*branch), (Some(*fork), join));
    }
    for (branch, _) in fork_rows {
        let arms = match tcx.hir_node(*branch) {
            rustc_hir::Node::Expr(e) => match e.kind {
                rustc_hir::ExprKind::Match(_, arms, _) => arms.len(),
                rustc_hir::ExprKind::If(..) | rustc_hir::ExprKind::Loop(..) => 2,
                // (A drawn short circuit: its operand runs or is skipped.)
                rustc_hir::ExprKind::Binary(..) if facts.short_circuit_branches.contains(branch) => {
                    routes.short_circuits.insert(branch_key(*branch));
                    2
                }
                _ => 0,
            },
            rustc_hir::Node::LetStmt(_) => 2,
            _ => 0,
        };
        routes.arm_counts.insert(branch_key(*branch), arms);
        if let Some(dead) = table.dead_arms(function, *branch).filter(|d| !d.is_empty()) {
            routes.dead_arms.insert(branch_key(*branch), dead.clone());
        }
        // (geoM: a `match` with a guard: the borrow checker also checks
        // each later arm as reached after an earlier guard fails.)
        if let rustc_hir::Node::Expr(rustc_hir::Expr { kind: rustc_hir::ExprKind::Match(_, match_arms, _), .. }) = tcx.hir_node(*branch) {
            if match_arms.iter().any(|a| a.guard.is_some()) { routes.guarded.insert(branch_key(*branch)); }
        }
        for index in 0..arms {
            if let Some(rows) = arm_own_rows(tcx, SourceArm { branch: *branch, index }) {
                routes.arm_rows.insert((branch_key(*branch), index), rows);
            }
        }
        let Some(at) = facts.legs.join(*branch) else { continue };
        routes.compiler_joins.insert(branch_key(*branch), bctx.line_of(body.source_info(at).span));
        let Some((_, Some(join))) = branch_rows.get(&branch_key(*branch)) else { continue };
        // (Only a conditional's join moved below its arms to the
        // expression's last row: a loop's rows past its head are its
        // body's, not code after a join.)
        let moved = !loop_branches.contains(branch) && end_rows.iter().any(|(b, end)| b == branch && end == join);
        if moved && *join > bctx.line_of(body.source_info(at).span) { routes.late_joins.push((at, *join)); }
    }
    geom.exit_paths = exit_paths;
    geom.branch_rows = branch_rows;
}

/// Stage 11 output: execution order, exit points, and drawn-row placement used by
/// per-place construction and the final `BodyModel`.
struct ExitPlan {
    exec_order: exec::ExecOrder,
    exit_points: Vec<exits::ExitPoint>,
    drawn_rows: drawn_rows::DrawnRows,
}

/// Stage 11: builds `ExecOrder`, computes exit points and sample routes, annotates
/// end occurrences with unblocked exits and bypassed chain-edge paths, and places
/// drawn rows (emitting `RV3_ROUTE_DUMP` if enabled).
fn resolve_exit_points_and_end_bypasses<'a, 'tcx>(
    bctx: &BuildCtx<'a, 'tcx>,
    st: &mut BuildState<'a, 'tcx>,
    route_setup: &RouteSetup,
    routes: &mut Routes,
    geom: &RegionGeometry,
) -> ExitPlan {
    let tcx = bctx.tcx;
    let body = bctx.body;
    let facts = bctx.facts;
    let function = bctx.function;
    let decided = &bctx.prep.decided;
    let samples = &bctx.prep.samples[..];
    let runs = &bctx.scan.runs;
    let body_name = &bctx.scan.body_name;
    let fork_rows = &route_setup.fork_rows;
    let continuations = &route_setup.continuations;
    let resumes = &route_setup.resumes;
    let exits = &route_setup.exits;
    let nesting = &geom.nesting;
    let arm_rows = &geom.arm_rows;
    let exit_paths = &geom.exit_paths;
    let dominators = body.basic_blocks.dominators();
    let after_join = |at: rustc_middle::mir::Location, join: rustc_middle::mir::Location| after_join_loc(dominators, at, join);
    let end_occurrences = &mut st.end_occurrences;
    // geo6 (b): the body's exit points and the routes its samples run on;
    // (a): the order its code runs in for drawing and the row plan read
    // from it. (Step A1: computed and dumped, `RV3_ROUTE_DUMP`; nothing
    // is drawn from them yet.)
    let exec_order = exec::ExecOrder::build(body, &routes.loops);
    let diverging_at: Vec<(rustc_middle::mir::Location, usize)> = routes.diverging.iter().map(|(row, _, at, _)| (*at, *row)).collect();
    let exit_inputs = exits::ExitInputs { tcx, body, legs: &facts.legs, decided: &decided, exits: &exits, loops: &routes.loops,
        diverging: diverging_at, samples, order: &exec_order,
        switches: facts.switches.iter().filter_map(|sw| Some((sw.edge.switch, sw.branch?, sw.arm))).collect() };
    let (mut exit_points, exits_unmapped, normal_paths) = exits::exit_points(&exit_inputs);
    let routed = exits::route_samples(&exit_inputs, &mut exit_points);
    // R2 (lfD): which ends no later code can observe before an early exit.
    let unblocked: Vec<Option<usize>> = end_occurrences.iter().map(|end| release_ends::end_before_exit(tcx, body, &exit_points, end)).collect();
    for (end, exit) in end_occurrences.iter_mut().zip(unblocked) { end.unblocked_exit = exit; }
    // lfI (K11): an end on one of several edges into an `else` (each a
    // failing test of a `&&` chain): on each other edge, the loan's end
    // that dominates that edge's test, which ended it before the test
    // ran (`take(wr)` in `if let Some(x) = o && { take(wr); true } &&
    // x > 5`), with its holder and call.
    {
        let doms = body.basic_blocks.dominators();
        let mut bypassed: Vec<(usize, Vec<(String, Option<String>, Option<String>)>)> = Vec::new();
        for (i, end) in end_occurrences.iter().enumerate() {
            if !end.conditional || !end.path.as_ref().is_some_and(|p| p.kind == PathKind::TestFails) { continue; }
            let at = end.occurrence.at;
            let Some(arm) = facts.entered(at, end.occurrence.successor) else { continue };
            let tests = release_ends::entry_tests(tcx, body, facts, arm);
            if !tests.iter().any(|(switch, _)| *switch == at) { continue; }
            let mut lines = Vec::new();
            for (switch, words) in tests.iter().filter(|(switch, _)| *switch != at) {
                let earlier = end_occurrences.iter().enumerate().find(|(j, other)| *j != i && other.loan == end.loan
                    && other.reason == EndReason::LoanEnds && other.occurrence.at.block != switch.block
                    && doms.dominates(other.occurrence.at.block, switch.block));
                if let Some((_, other)) = earlier {
                    let holder = other.holders.iter().find(|h| h.live || h.proven).or(other.holders.first()).map(|h| h.place.name.clone());
                    lines.push((words.clone(), holder, other.call_return.clone()));
                }
            }
            if !lines.is_empty() { bypassed.push((i, lines)); }
        }
        for (i, lines) in bypassed { end_occurrences[i].bypassed = lines; }
    }
    // lfT (R5, G3): an end after a loop that its exits reach on paths
    // that differ (`take(loop { if c { break ra; } else { break rb; } })`):
    // on some exits the loan had already ended, by an end of it that
    // every path to that exit runs (MIR dominance; an end on a switch
    // edge counts where the edge is its successor's only way in). The
    // end's path is the exits it is live on; `bypassed` names the
    // others, with that earlier end's holder and call.
    {
        let doms = body.basic_blocks.dominators();
        let preds = crate::facts::graph::Inputs(body);
        let loops = release_ends::loop_break_exits(tcx, body, &runs);
        let reaches = |from: rustc_middle::mir::BasicBlock, to: rustc_middle::mir::BasicBlock| {
            let mut seen = BTreeSet::new();
            let mut work = vec![from];
            while let Some(b) = work.pop() {
                if b == to { return true; }
                if !seen.insert(b) { continue; }
                work.extend(crate::facts::graph::borrow_edges(body[b].terminator()).filter(|s| runs.contains(s)));
            }
            false
        };
        let mut found: Vec<(usize, PathId, Vec<(String, Option<String>, Option<String>)>)> = Vec::new();
        for (i, end) in end_occurrences.iter().enumerate() {
            if end.reason != EndReason::LoanEnds || end.conditional || end.path.is_some() || !end.bypassed.is_empty() { continue; }
            let at = end.occurrence.at;
            let span = body.source_info(at).span.source_callsite();
            for (id, loop_span, exits) in &loops {
                // (Exits the end comes after: the end is outside the loop,
                // reached from every exit.)
                if exits.len() < 2 || loop_span.source_callsite().contains(span)
                    || !exits.iter().all(|e| reaches(e.block, at.block)) { continue; }
                let Some(words) = exits.iter().map(|e| release_ends::loop_exit_words(tcx, e.jump, e.exhaustion)).collect::<Option<Vec<_>>>() else { continue };
                let Some(issue) = facts.loans.iter().find(|l| l.loan == end.loan).and_then(|l| l.issue) else { continue };
                let mut live = Vec::new();
                let mut ended = Vec::new();
                let mut unissued = 0;
                let mut uncertain = false;
                for (exit, words) in exits.iter().zip(words) {
                    // (An exit the loan's borrow can't reach was never lent
                    // on (`break &mut third`'s loan, on the other exits);
                    // one it reaches without every path issuing it may or
                    // may not carry it, `ra = if local { &a } else { .. }`:
                    // nothing is said.)
                    if !reaches(issue.block, exit.block) { unissued += 1; continue; }
                    let earlier = end_occurrences.iter().find(|other| other.loan == end.loan && other.occurrence != end.occurrence
                        && other.reason == EndReason::LoanEnds && {
                            let block = match other.occurrence.successor {
                                Some(to) if preds[to.block].len() == 1 => to.block,
                                _ => other.occurrence.at.block,
                            };
                            doms.dominates(block, exit.block) && !doms.dominates(block, at.block)
                        });
                    match earlier {
                        Some(other) => {
                            let holder = other.holders.iter().find(|h| h.live || h.proven).or(other.holders.first()).map(|h| h.place.name.clone());
                            ended.push((words, holder, other.call_return.clone()));
                        }
                        None if doms.dominates(issue.block, exit.block) => live.push(words),
                        None => uncertain = true,
                    }
                }
                if uncertain || live.is_empty() || ended.is_empty() && unissued == 0 { continue; }
                let path = PathId { branch: crate::facts::draw_model::branch_key(*id), arm: 0, kind: PathKind::LoopBreak,
                    words: Some(live.join(" or ")) };
                found.push((i, path, ended));
                break;
            }
        }
        for (i, path, ended) in found { end_occurrences[i].path = Some(path); end_occurrences[i].bypassed = ended; }
    }
    // (Where a sample's code is written: an arm entry on its arm's entry
    // row, `place`'s `entry_row`.)
    let preferred_row = |sample: &Sample| match sample.boundary {
        LegBoundary::ArmEntry(arm) => {
            let fork = fork_rows.iter().find(|(b, _)| *b == arm.branch).map(|(_, r)| *r).filter(|fork| sample.row < *fork);
            arm_rows.iter().find(|(a, _)| *a == arm).map(|(_, r)| *r)
                .filter(|r| *r <= sample.row || fork.is_some()).or(fork).unwrap_or(sample.row)
        }
        _ => sample.row,
    };
    let row_inputs: Vec<drawn_rows::RowInput> = routed.iter().filter_map(|r| {
        let sample = &samples[r.sample];
        let at = point_locations(sample.output).first().copied()?;
        Some(drawn_rows::RowInput { key: drawn_rows::ObservationKey { sample: r.sample, exit: r.exit.map(|e| e.0) }, point: sample.output,
            preferred: preferred_row(sample), route: leg_label(&r.route), pinned: None,
            capture: facts.capture.contains(&at), exempt: facts.floor_exempt.contains(&at) })
    }).collect();
    // (An exit's tail is pinned to the row its departure is drawn on.)
    let departure_row = |e: &exits::ExitPoint, rows: &BTreeMap<drawn_rows::ObservationKey, usize>| e.departure_samples.iter()
        .filter_map(|&s| rows.get(&drawn_rows::ObservationKey { sample: s, exit: None })).max().copied();
    let drawn_rows = drawn_rows::DrawnRows::place(&exec_order, row_inputs, |input, rows| {
        let e = &exit_points[input.key.exit? as usize];
        Some(departure_row(e, rows).unwrap_or(e.row))
    });
    for e in &mut exit_points {
        if let Some(row) = e.departure_samples.iter().filter_map(|&s| drawn_rows.get(drawn_rows::ObservationKey { sample: s, exit: None })).max() { e.row = row; }
    }
    if debug().route_dump {
        let loc = |l: &rustc_middle::mir::Location| format!("{l:?}");
        let locs = |ls: &BTreeSet<rustc_middle::mir::Location>| ls.iter().map(loc).collect::<Vec<_>>().join(",");
        eprintln!("RV3_ROUTE fn {body_name} line {} acyclic {} loops {}", function.line, exec_order.acyclic,
            exec_order.loops.iter().map(|lp| format!("{:?}:{}->{:?}", lp.head, lp.blocks.len(), lp.exits)).collect::<Vec<_>>().join(" "));
        for (arm, point) in facts.legs.entries() { eprintln!("RV3_ARM_ENTRY {} {point:?}", leg_label(&[arm])); }
        for (arm, point) in facts.legs.exits() { eprintln!("RV3_ARM_EXIT {} {point:?}", leg_label(&[arm])); }
        for sw in &facts.switches { eprintln!("RV3_SWITCH {:?}->{:?} branch {:?} arm {:?}", sw.edge.switch, sw.edge.successor, sw.branch.map(|b| b.local_id), sw.arm); }
        for e in &exit_points {
            eprintln!("RV3_EXIT {} {:?} L{}:{} row {} target {:?} route [{}] own [{}] departure [{}] samples {:?} tail [{}] stops [{}] code_stop {} hir {:?}",
                e.id.0, e.kind, e.written.0, e.written.1, e.row, e.target, leg_label(&e.route), locs(&e.own),
                e.departure.iter().map(|(f, t)| format!("{f:?}->{t:?}")).collect::<Vec<_>>().join(","), e.departure_samples,
                locs(&e.tail), locs(&e.stops), e.stopped_at_code, e.hir.map(|h| h.local_id));
        }
        for (e, why) in &exits_unmapped {
            eprintln!("{} {:?} L{}:{} {why}", if *why == "never runs" { "RV3_EXIT_DEAD" } else { "RV3_EXIT_UNMAPPED" }, e.kind, e.at.0, e.at.1);
        }
        // (Tails against rows.rs's rule 4: every location a `break`'s,
        // `return`'s or `?`'s path runs there is on its exit's tail.)
        for (at, owners) in &facts.row_exit_paths {
            for x in owners {
                let exit = exit_points.iter().filter(|e| e.own.contains(x) || e.departure.iter().any(|(f, _)| f == x)).min_by_key(|e| e.own.len());
                let covered = exit.is_some_and(|e| e.tail.contains(at) || e.own.contains(at));
                eprintln!("RV3_ROWEXIT {at:?} exit {x:?} {} {} covered {covered}", exit.map_or("none".to_owned(), |e| format!("{:?} {}", e.kind, e.id.0)),
                    if normal_paths.contains(at) { "shared" } else { "own" });
            }
        }
        for r in &routed {
            let s = &samples[r.sample];
            let key = drawn_rows::ObservationKey { sample: r.sample, exit: r.exit.map(|e| e.0) };
            let old = canonical_sample_leg(s, r.sample, &continuations, &resumes, &exit_paths, &nesting, &after_join, &routes.in_arm);
            eprintln!("RV3_OBS {} {:?} {:?} topo {:?} raw [{}] route [{}] exit {} pref {} drawn {} old [{}]{}", r.sample, s.output, s.boundary, exec_order.key(s.output),
                leg_label(&s.leg), leg_label(&r.route), r.exit.map_or("-".to_owned(), |e| e.0.to_string()), preferred_row(s),
                drawn_rows.get(key).map_or("-".to_owned(), |r| r.to_string()), leg_label(&old),
                if exit_paths.contains_key(&r.sample) { " exit_path" } else { "" });
        }
        for (route, a, ra, b, rb) in &drawn_rows.inversions {
            eprintln!("RV3_ROW_ORDER [{route}] {} {:?} row {ra} then {} {:?} row {rb}", a.sample, a.exit, b.sample, b.exit);
        }
    }
    routes.routed = routed.clone();
    routes.exit_points = exit_points.clone();
    ExitPlan {
        exec_order,
        exit_points,
        drawn_rows,
    }
}

/// Stage 12 output: site arena, per-place models (`places`, `places_by_local`,
/// `places_by_locals`), identity census, temporary models, and synthetic place types.
struct BuiltPlaces {
    arena: SiteArena,
    places: PlaceModels,
    places_by_local: PlaceModels,
    places_by_locals: PlaceModels,
    identity: IdentityCensus,
    temporaries: BTreeMap<usize, TempPlaceModel>,
    synthetic_types: BTreeMap<PlaceId, crate::facts::semantics::ValueType>,
}

/// Stage 12a: builds `PlaceModel` instances for every named column group, per-local
/// column, and shared column set via `BodyModel::place`, populating `SiteArena`.
fn build_place_models<'a, 'tcx>(
    bctx: &BuildCtx<'a, 'tcx>,
    st: &BuildState<'a, 'tcx>,
    route_setup: &RouteSetup,
    routes: &Routes,
    geom: &RegionGeometry,
    exit_plan: &ExitPlan,
) -> BuiltPlaces {
    let body = bctx.body;
    let facts = bctx.facts;
    let table = bctx.table;
    let function = bctx.function;
    let shared = bctx.shared;
    let samples = &bctx.prep.samples[..];
    let terminals = &bctx.prep.terminals;
    let arm_ends = &bctx.prep.arm_ends;
    let let_bindings = &bctx.let_and_jumps.let_bindings;
    let arm_jumps = &bctx.let_and_jumps.arm_jumps;
    let by_sample = &st.by_sample;
    let ctx = &st.ctx;
    let inherited_ends = &st.inherited_ends;
    let reinit_fields = &st.reinit_fields;
    let extra = &st.extra;
    let fork_rows = &route_setup.fork_rows;
    let continuations = &route_setup.continuations;
    let resumes = &route_setup.resumes;
    let leaving_arms = &route_setup.leaving_arms;
    let rpo = &geom.rpo;
    let targets = &geom.targets;
    let dead_points = &geom.dead_points;
    let nesting = &geom.nesting;
    let arm_rows = &geom.arm_rows;
    let end_rows = &geom.end_rows;
    let exit_paths = &geom.exit_paths;
    let _drawn_rows = &exit_plan.drawn_rows;
    let dominators = body.basic_blocks.dominators();
    let dominates = |a: rustc_middle::mir::BasicBlock, b: rustc_middle::mir::BasicBlock| dominators.dominates(a, b);
    let after_join = |at: rustc_middle::mir::Location, join: rustc_middle::mir::Location| after_join_loc(dominators, at, join);
    let joins_at = |branch: rustc_hir::HirId| facts.legs.join(branch);
    let loop_branches = &route_setup.loop_branches;
    let branch_rows = &geom.branch_rows;
    let returning_arms = &route_setup.returning_arms;
    let regions = &geom.regions;
    let exit_storage_ends = &route_setup.exit_storage_ends;
    let _ = leaving_arms;
    // Per place: boundaries, intervals per leg, forks, holes.
    // (Task A: every observation is a site of the body's arena.)
    let mut arena = SiteArena::default();
    arena.exits.clone_from(&st.param_exits);
    for s in &bctx.facts.switches {
        if let (Some(branch), Some(arm)) = (s.branch, s.arm) {
            let branch = branch_key(branch);
            if !bctx.facts.claim_guards.contains(&(s.edge, branch)) {
                arena.arm_edges.entry((branch, arm)).or_default().push((s.edge.switch, s.edge.successor.start_location()));
            }
        }
    }
    let groups: BTreeMap<&str, BTreeSet<PlaceId>> = facts.columns.iter()
        .fold(BTreeMap::new(), |mut acc, c| { acc.entry(c.name.as_str()).or_default().insert(c.place.clone()); acc });
    let mut places = PlaceModels::default();
    let mut places_by_local = PlaceModels::default();
    for (&name, ids) in &groups {
        let ids: Vec<_> = ids.iter().cloned().collect();
        let set: BTreeSet<_> = ids.iter().map(|id| id.local).collect();
        // One place per MIR local: same-name bindings stay apart.
        for id in &ids {
            let only = BTreeSet::from([id.local]);
            let column = RowPlanColumn { places: std::slice::from_ref(id), synthetic: None };
            let model = BodyModel::place(name, column, &only, samples, &by_sample, &ctx, &fork_rows,
                extra.get(name).map_or(&[][..], Vec::as_slice), &terminals, table, function, &joins_at, &continuations, &rpo, &loop_branches, &resumes, &branch_rows, &targets, &arm_rows, &end_rows, &nesting, &returning_arms, &regions, &dominates, &after_join, &dead_points, &exit_storage_ends, &exit_paths, &inherited_ends, &arm_ends, &arm_jumps, &let_bindings, &reinit_fields, &routes, &Default::default(), &mut arena);
            if ids.len() == 1 { places.insert(arena.places[model.place_ix.0 as usize].typed.clone(), model.clone()); }
            places_by_local.insert(arena.places[model.place_ix.0 as usize].typed.clone(), model);
        }
        if ids.len() > 1 {
            // Presentation groups retain the exact set of compiler places.
            let column = RowPlanColumn { places: &ids, synthetic: None };
            let model = BodyModel::place(name, column, &set, samples, &by_sample, &ctx, &fork_rows,
                extra.get(name).map_or(&[][..], Vec::as_slice), &terminals, table, function, &joins_at, &continuations, &rpo, &loop_branches, &resumes, &branch_rows, &targets, &arm_rows, &end_rows, &nesting, &returning_arms, &regions, &dominates, &after_join, &dead_points, &exit_storage_ends, &exit_paths, &inherited_ends, &arm_ends, &arm_jumps, &let_bindings, &reinit_fields, &routes, &Default::default(), &mut arena);
            places.insert(arena.places[model.place_ix.0 as usize].typed.clone(), model);
        }
    }
    // The columns registration draws several locals in: a place for
    // exactly those locals (its column's own, `column_place`).
    let mut places_by_locals = PlaceModels::default();
    for (name, ids) in shared {
        if places.contains_key(ids) || places_by_locals.contains_key(ids) { continue; }
        let set = ids.iter().map(|p| p.local).collect();
        let column = RowPlanColumn { places: ids, synthetic: None };
        let model = BodyModel::place(name, column, &set, samples, &by_sample, &ctx, &fork_rows,
            extra.get(name).map_or(&[][..], Vec::as_slice), &terminals, table, function, &joins_at, &continuations, &rpo, &loop_branches, &resumes, &branch_rows, &targets, &arm_rows, &end_rows, &nesting, &returning_arms, &regions, &dominates, &after_join, &dead_points, &exit_storage_ends, &exit_paths, &inherited_ends, &arm_ends, &arm_jumps, &let_bindings, &reinit_fields, &routes, &Default::default(), &mut arena);
        places_by_locals.insert(arena.places[model.place_ix.0 as usize].typed.clone(), model);
    }
    places_by_local.order_for_display();
    places_by_locals.order_for_display();
    // M0: the identity census (`IdentityCensus`).
    let identity = IdentityCensus::default();
    // M0 item 4: what each reference column can contain at each cell.
    BuiltPlaces {
        arena,
        places,
        places_by_local,
        places_by_locals,
        identity,
        temporaries: BTreeMap::new(),
        synthetic_types: BTreeMap::new(),
    }
}

/// Stage 12b: resolves reference contents and boundary targets for every built
/// `PlaceModel` (single-local and shared multi-local columns) using `ModelFlow`.
fn resolve_place_contents<'a, 'tcx>(
    bctx: &BuildCtx<'a, 'tcx>,
    built: &mut BuiltPlaces,
) {
    let tcx = bctx.tcx;
    let body = bctx.body;
    let facts = bctx.facts;
    let table = bctx.table;
    let function = bctx.function;
    let flow = &bctx.prep.flow;
    let joins_at = |branch: rustc_hir::HirId| facts.legs.join(branch);
    let arena = &built.arena;
    let places = &mut built.places;
    let places_by_local = &mut built.places_by_local;
    let places_by_locals = &mut built.places_by_locals;
    let identity = &mut built.identity;
    let column_places: BTreeMap<PlaceId, Place<'tcx>> = facts.columns.iter().filter_map(|c|
        Some((c.place.clone(), mir_place(tcx, body, &c.place)?))).collect();
    // (Each branch's join, by its key: an arm leg's cell on the edge into
    // its own branch's join observes that arm's value, not the join's,
    // which merges every arm's: `edge_value_location`.)
    let branch_joins: BTreeMap<BranchId, rustc_middle::mir::Location> = facts.switches.iter().filter_map(|s| s.branch)
        .filter_map(|branch| Some((branch_key(branch), facts.legs.join(branch)?))).collect();
    // (Only on a row of the arm's own: where a sibling arm is observed on
    // the same row, `if c { &a } else { &b }` on one line, the row's
    // marks state the joined value.)
    let observed_at = |cells: &BTreeMap<(Leg, usize), CellRef>, (leg, row): &(Leg, usize), cref: CellRef| {
        let parent = leg.parent();
        let branch = leg.0.last().map(|(b, _)| b);
        let join = branch.and_then(|b| branch_joins.get(b));
        // (fubatch2 item 1: a sibling arm that leaves for the same join
        // on this row too; not one only entered here, the arm after a
        // guard that turned out false on this row, whose path the arm
        // that matched doesn't carry.)
        let sibling = |((l, r), c): (&(Leg, usize), &CellRef)| r == row && l != leg
            && l.parent() == parent && l.0.last().map(|(b, _)| b) == branch
            && matches!(c, CellRef::Point(SegmentPoint::Edge { to, .. }) if Some(to) == join);
        match cref {
            CellRef::Point(SegmentPoint::Edge { from, to }) if join == Some(&to) && !cells.iter().any(sibling) =>
                edge_value_location(body, from, to),
            CellRef::Point(point) => point_location(body, point),
            CellRef::Join(branch) => joins_at(branch),
        }
    };
    for model in places.values_mut().chain(places_by_local.values_mut()) {
        let [local] = model.locals.iter().copied().collect::<Vec<_>>()[..] else { continue };
        let Some(&column) = arena.places[model.place_ix.0 as usize].typed.first().and_then(|p| column_places.get(p)) else { continue };
        if !column.ty(body, tcx).ty.is_ref() {
            for (key, cref) in &model.cell_after {
                let Some(at) = observed_at(&model.cell_after, key, *cref) else { continue };
                let targets = flow.at(at).reference_targets(column, at, &facts.call_relationships);
                if targets.iterator && targets.unknown.is_empty() && !targets.targets.is_empty() {
                    let targets: Option<Vec<_>> = targets.targets.iter().map(|target|
                        reference_target(tcx, body, facts, &flow, target, None)).collect();
                    if let Some(targets) = targets { model.iterator_contents.insert(key.clone(), targets); }
                }
                let mut stored = Vec::new();
                for (component, targets) in flow.at(at).reference_components(column, at, &facts.call_relationships) {
                    if !targets.unknown.is_empty() || targets.targets.is_empty() { continue; }
                    let Some(label) = reference_place_phrase(tcx, body, facts, component) else { continue };
                    // A callee summary describes a variant's reference
                    // conditional on that variant existing. Enumerating
                    // both Result payloads does not prove both are stored.
                    let optional = targets.absent || component.projection.iter()
                        .any(|p| matches!(p, ProjectionElem::Downcast(..)));
                    let pointee = component.ty(body, tcx).ty.builtin_deref(true);
                    let targets: Option<Vec<_>> = targets.targets.iter().map(|target|
                        reference_target(tcx, body, facts, &flow, target, pointee)).collect();
                    if let Some(targets) = targets {
                        stored.push(StoredReference { component: EndPlace::with_phrase(tcx, component, label), targets, optional });
                    }
                }
                if !stored.is_empty() { model.carried_contents.insert(key.clone(), stored); }
            }
            continue;
        }
        for b in &mut model.boundaries {
            let Some(at) = b.at else { continue };
            if let Some(StatementKind::Assign(a)) = body[at.block].statements.get(at.statement_index).map(|st| &st.kind) {
                b.parent_store = a.0.local == column.local && a.0.projection.len() < column.projection.len()
                    && !a.0.projection.contains(&ProjectionElem::Deref)
                    && crate::facts::flow::encloses_place(&a.0, &column);
            }
        }
        // (A trunk row with arms of its own: its cell after the row is the
        // table's merged state, not one sample.)
        let branching: BTreeSet<usize> = model.cell_after.keys().filter(|(leg, _)| !leg.is_empty()).map(|(_, row)| *row).collect();
        let mut observations: BTreeMap<_, Vec<_>> = model.cell_after.iter().filter(|((leg, row), _)| !leg.is_empty() || !branching.contains(row)).filter_map(|(key, cref)| {
            let at = observed_at(&model.cell_after, key, *cref)?;
            Some((key.clone(), vec![at]))
        }).collect();
        for row in &facts.rows {
            if !row.provenance_points.is_empty() && table.cell(function, &PlaceId::new(tcx, column), row.line, row.line)
                .is_some_and(|cell| cell.local == Some(local)) {
                observations.insert((Leg::default(), row.line), row.provenance_points.clone());
            }
        }
        // (What the column can contain at these MIR points, from the
        // value flow, or why it isn't known.)
        let resolve = |points: &[rustc_middle::mir::Location], checked: bool| {
            let mut targets = crate::facts::flow::ReferenceTargets::default();
            let mut raw = crate::facts::flow::Provenance::default();
            for &at in points {
                // Contents describe the checked state. Even when a constant
                // switch has only one runtime successor, a reference from
                // the other edge can still restrict access after the join.
                let view = if checked { &flow.checked } else { flow.at(at) };
                targets.add(view.reference_targets(column, at, &facts.call_relationships));
                raw.add(view.value(column, at, crate::facts::flow::Stop::Contents));
            }
            let mut contents = Vec::new();
            // (A constant's data is a referent too, G5's "can refer to
            // "a" or "b"", when every constant is named.)
            let constants: Option<Vec<_>> = targets.constants.iter().map(|&c| constant_target(tcx, body, c)).collect();
            if let Some(constants) = constants.filter(|c| !c.is_empty()) {
                targets.unknown.remove("constant reference");
                contents.extend(constants);
            }
            let mut why = targets.unknown.first().copied();
            for target in &targets.targets {
                let Some(target) = reference_target(tcx, body, facts, &flow, target, column.ty(body, tcx).ty.builtin_deref(true)) else {
                    why = Some("unnamed referent"); continue;
                };
                contents.push(target);
            }
            if contents.is_empty() && why.is_none() { why = Some("no reference target"); }
            (why.map_or_else(|| Ok(contents), Err), targets, raw)
        };
        let mut contents: BTreeMap<_, _> = observations.iter().map(|(key, points)| {
            let (contents, targets, raw) = resolve(points, true);
            if debug().flow_dump {
                eprintln!("FLOW {} {key:?} at {points:?} {column:?} -> {contents:?} {raw:?}", model.name);
            }
            *identity.contents.entry(contents.as_ref().err().copied().unwrap_or("known").to_owned()).or_default() += 1;
            *identity.provenance.entry(raw.class()).or_default() += 1;
            *identity.reference_provenance.entry(targets.class()).or_default() += 1;
            (key.clone(), contents.ok())
        }).collect();
        // (S2: on a row where an arm stores its value into the binding
        // before its `let` finishes, the row's cell after can be the
        // join's, where every arm's value meets: the marks there state
        // the arm's own value, the contents just after its store.)
        let mut staged: BTreeMap<(Leg, usize), Vec<rustc_middle::mir::Location>> = BTreeMap::new();
        for b in model.boundaries.iter().filter(|b| b.staged.is_some()) {
            if let Some(at) = b.at.and_then(|at| point_location(body, SegmentPoint::After(at))) {
                staged.entry((b.leg.clone(), b.row)).or_default().push(at);
            }
        }
        for (key, points) in staged {
            if let (Ok(targets), _, _) = resolve(&points, true) { contents.insert(key, Some(targets)); }
        }
        // (An or-pattern's alternatives each store the binding on one
        // row and leg, `(Some(ref x), _) | (_, Some(ref x))`: the row's
        // cell after is one of them, sampled last; what the binding can
        // refer to after the row is any of theirs.)
        let mut stores: BTreeMap<(Leg, usize), Vec<rustc_middle::mir::Location>> = BTreeMap::new();
        for b in model.boundaries.iter().filter(|b| b.staged.is_none() && (b.effects.contains(&EffectKind::Init) || b.effects.contains(&EffectKind::Repoint))) {
            if let Some(at) = b.at { stores.entry((b.leg.clone(), b.row)).or_default().push(at); }
        }
        // (rtfix1 F5: an alternative tried after an earlier one failed,
        // `Ok(ref mut s) | Err(ref mut s) if …`, is sampled on a leg that
        // extends the first alternative's: it stores the binding on the
        // same row, so the shorter leg's mark can refer to either.)
        let nested: Vec<((Leg, usize), Vec<rustc_middle::mir::Location>)> = stores.iter()
            .map(|((leg, row), _)| ((leg.clone(), *row), stores.iter()
                .filter(|((other, r), _)| r == row && other.0.len() > leg.0.len() && other.0.starts_with(&leg.0))
                .flat_map(|(_, more)| more.iter().copied()).collect()))
            .collect();
        // (Each of those stores is how a path into the row's arm gets
        // the binding, the later one after the earlier alternative's
        // guard failed: what the binding can refer to there is any of
        // theirs, even where the CFG lets one store reach the other.)
        let mut tried_after: BTreeSet<(Leg, usize)> = BTreeSet::new();
        for (key, more) in nested {
            if more.is_empty() { continue; }
            if let Some(ats) = stores.get_mut(&key) { ats.extend(more); tried_after.insert(key); }
        }
        for (key, ats) in stores {
            let alternatives = ats.len() > 1 && (tried_after.contains(&key) || ats.iter().enumerate().all(|(i, &a)| ats[i + 1..].iter().all(|&b|
                !reaches_in_pass(body, a, b) && !reaches_in_pass(body, b, a))));
            if !alternatives { continue; }
            let points: Vec<_> = ats.iter().filter_map(|&at| point_location(body, SegmentPoint::After(at))).collect();
            if points.len() != ats.len() { continue; }
            if let (Ok(targets), _, _) = resolve(&points, true) {
                contents.insert(key.clone(), Some(targets));
                model.alternative_stores.insert(key);
            }
        }
        // (fubatch2 item 1, #1068: an arm whose code is entered by more
        // than one path, an `else` reached both when a let-chain's
        // pattern fails and after its later condition assigned `r = &s`
        // and turned out false, or the arm after a failed guard: a row
        // observed on one of those paths only, before they meet, leaves
        // the lane holding what every path brings to where they meet,
        // the next row's input, which a path that runs reaches without
        // passing that observation.
        // What the reference can refer to over the stroke is then any
        // of theirs, as the failed test's mark says. Not where the next
        // input is at or past the join of a branch the lane is an arm
        // of: there the other paths are the sibling arms', which the
        // arm's own lane doesn't carry.)
        let dominators = body.basic_blocks.dominators();
        let merged: Vec<((Leg, usize), Vec<rustc_middle::mir::Location>)> = contents.keys()
            .filter(|(leg, _)| !leg.is_empty())
            .filter_map(|key| {
                let (leg, row) = key;
                let points = observations.get(key)?;
                let (_, next) = model.cell_before.range((leg.clone(), row + 1)..=(leg.clone(), usize::MAX)).next()?;
                let next = point_location(body, *next)?;
                let past_join = leg.0.iter().filter_map(|(b, _)| branch_joins.get(b)).any(|join| join.dominates(next, dominators));
                (!past_join && !points.is_empty() && reached_around(body, points, next))
                    .then(|| (key.clone(), points.iter().copied().chain([next]).collect()))
            })
            .collect();
        for (key, points) in merged {
            if !matches!(contents.get(&key), Some(Some(_))) || model.alternative_stores.contains(&key) { continue; }
            if let (Ok(targets), _, _) = resolve(&points, true) { contents.insert(key, Some(targets)); }
        }
        // (vfix14a2, NC7: a trunk row whose code leaves it only into a
        // join, an arm's `} else {` going on past the `if`, is observed
        // where the arms meet: the referents of every arm. The stroke
        // below the row is on the paths that go on to the next row, the
        // other arm's, and none of those passes the join first: it holds
        // what that next row's input holds.)
        let preds = crate::facts::graph::Inputs(body);
        // (The next row's inputs, on any leg: the trunk may have none there,
        // the arm's code alone runs on it.)
        let into_join: Vec<((Leg, usize), Vec<rustc_middle::mir::Location>)> = contents.keys()
            .filter(|(leg, _)| leg.is_empty())
            .filter_map(|key| {
                let points = observations.get(key)?;
                let next_row = model.cell_before.keys().map(|(_, r)| *r).filter(|r| *r > key.1).min()?;
                let next: Vec<_> = model.cell_before.iter().filter(|((_, r), _)| *r == next_row)
                    .filter_map(|(_, p)| point_location(body, *p)).collect();
                let joins = !points.is_empty() && !next.is_empty() && points.iter().all(|p| p.statement_index == 0
                    && preds[p.block].iter().filter(|b| !body[**b].is_cleanup).count() > 1
                    && next.iter().all(|n| p != n && !reaches_in_pass(body, *p, *n)));
                joins.then(|| (key.clone(), next))
            })
            .collect();
        for (key, next) in into_join {
            if !matches!(contents.get(&key), Some(Some(_))) || model.alternative_stores.contains(&key) { continue; }
            if let (Ok(targets), _, _) = resolve(&next, true) { contents.insert(key, Some(targets)); }
        }
        // Only a strict subset at the same observation can narrow a
        // last-use explanation. Never narrow a merged store or arm entry
        // using a different sample.
        for (key, points) in &observations {
            let Some(Some(all)) = contents.get(key) else { continue };
            if all.len() < 2 || model.alternative_stores.contains(key) { continue; }
            if let Ok(actual) = resolve(points, false).0 {
                if actual.len() < all.len() && actual.iter().all(|t| all.contains(t))
                    && resolve(points, true).0.as_ref() == Ok(all) {
                    model.runtime_targets.insert(key.clone(), actual);
                }
            }
        }
        model.contents = contents;
    }
    // Registration can share one column across successive loop bindings
    // with the same spelling. Select the MIR local from each cell before
    // resolving its value; a display name cannot select the reference.
    for model in places.values_mut().chain(places_by_locals.values_mut()).filter(|m| m.locals.len() > 1) {
        for (key, cref) in &model.cell_after {
            let CellRef::Point(point) = *cref else { continue };
            let ids = &arena.places[model.place_ix.0 as usize].typed;
            let column = RowPlanColumn { places: ids, synthetic: None };
            let Some(local) = table.row_plan_cell(function, column, point).and_then(|c| c.cell.ok()).and_then(|c| c.local) else { continue };
            let Some(&column) = ids.iter().find(|p| p.local == local).and_then(|p| column_places.get(p)) else { continue };
            if !column.ty(body, tcx).ty.is_ref() { continue; }
            let Some(at) = observed_at(&model.cell_after, key, *cref) else { continue };
            let targets = flow.at(at).reference_targets(column, at, &facts.call_relationships);
            let contents = (targets.unknown.is_empty() && targets.constants.is_empty() && !targets.targets.is_empty())
                .then(|| targets.targets.iter().map(|target| reference_target(tcx, body, facts, &flow, target,
                    column.ty(body, tcx).ty.builtin_deref(true))).collect::<Option<Vec<_>>>()).flatten();
            model.contents.insert(key.clone(), contents);
        }
    }
}

/// Stage 12c: builds `TempPlaceModel` entries for temporary places with cells,
/// records `ValueType` metadata for synthetic places, and adds synthetic places to `places`.
fn build_temporary_models<'a, 'tcx>(
    bctx: &BuildCtx<'a, 'tcx>,
    st: &BuildState<'a, 'tcx>,
    route_setup: &RouteSetup,
    routes: &Routes,
    geom: &RegionGeometry,
    created_temps: &BTreeSet<Local>,
    built: &mut BuiltPlaces,
) {
    let tcx = bctx.tcx;
    let body = bctx.body;
    let facts = bctx.facts;
    let table = bctx.table;
    let function = bctx.function;
    let samples = &bctx.prep.samples[..];
    let terminals = &bctx.prep.terminals;
    let arm_ends = &bctx.prep.arm_ends;
    let let_bindings = &bctx.let_and_jumps.let_bindings;
    let arm_jumps = &bctx.let_and_jumps.arm_jumps;
    let typing_env = bctx.scan.typing_env;
    let by_sample = &st.by_sample;
    let ctx = &st.ctx;
    let inherited_ends = &st.inherited_ends;
    let reinit_fields = &st.reinit_fields;
    let extra = &st.extra;
    let fork_rows = &route_setup.fork_rows;
    let continuations = &route_setup.continuations;
    let loop_branches = &route_setup.loop_branches;
    let resumes = &route_setup.resumes;
    let returning_arms = &route_setup.returning_arms;
    let exit_storage_ends = &route_setup.exit_storage_ends;
    let rpo = &geom.rpo;
    let targets = &geom.targets;
    let dead_points = &geom.dead_points;
    let nesting = &geom.nesting;
    let arm_rows = &geom.arm_rows;
    let end_rows = &geom.end_rows;
    let regions = &geom.regions;
    let exit_paths = &geom.exit_paths;
    let branch_rows = &geom.branch_rows;
    let dominators = body.basic_blocks.dominators();
    let dominates = |a: rustc_middle::mir::BasicBlock, b: rustc_middle::mir::BasicBlock| dominators.dominates(a, b);
    let after_join = |at: rustc_middle::mir::Location, join: rustc_middle::mir::Location| after_join_loc(dominators, at, join);
    let joins_at = |branch: rustc_hir::HirId| facts.legs.join(branch);
    let mut arena = &mut built.arena;
    let places = &mut built.places;
    let synthetic = facts.temporary_places();
    let mut temporaries: BTreeMap<usize, TempPlaceModel> = BTreeMap::new();
    for temp in &facts.temps {
        let place = PlaceId { local: temp.local, projection: Vec::new() };
        let name = synthetic_name(&place);
        let extended = temp.extended || temp.extension.is_some();
        let for_loop_call = temp.created_at.iter().filter_map(|&at| producing_call(body, at))
            .find(|&call| occurrence_protocol(tcx, body, call) == Some("for-loop"));
        temporaries.insert(temp.local.index(), TempPlaceModel {
            local: temp.local.index(),
            name,
            row: temp.created_line,
            extended,
            held_by: temp.held_by.clone(),
            what: temp.what.clone(),
            returned_by: temp.returned_by.clone(),
            returned_by_call: temp.returned_by_call,
            iterator: temp.iterator_binding.is_some(),
            for_loop_call,
            for_loop_inputs: for_loop_call.map(|call| call_operand_stores(body, call)).unwrap_or_default(),
            statement_scope: temp.statement_scope,
            assign_desugar: temp.assign_desugar,
            needs_drop: temp.needs_drop,
            created: created_temps.contains(&temp.local),
            created_at: temp.created_at.clone(),
            moves: temp.moves.iter().filter(|m| m.from.local == temp.local).map(|m| TempMoveModel {
                at: m.at, whole: m.from.projection.is_empty(),
                variant: m.from.projection.iter().any(|p| matches!(p, crate::facts::schema::EndProjection::Downcast(_))),
                part: m.field.clone().filter(|_| !m.from.projection.is_empty()),
                to: m.to.clone(), after: m.after, staged_in: staged_in(tcx, body, facts, m),
                staged_takes: staged_takes(tcx, body, facts, m),
            }).collect(),
        });
    }
    let mut synthetic_types = BTreeMap::new();
    for place in &synthetic {
        let name = synthetic_name(place);
        if let Some(ty) = transient_ty(tcx, body, place) {
            synthetic_types.insert(place.clone(), crate::facts::semantics::ValueType::of(tcx, typing_env, ty));
        }
        temporaries.entry(place.local.index()).or_insert_with(|| TempPlaceModel {
            local: place.local.index(),
            name: name.clone(),
            row: facts.rows.iter().find_map(|r| r.facts.iter().any(|ev| matches!(&ev.fact, Fact::TempDrop { place: p, .. } if p == place)).then_some(r.line)).unwrap_or(function.line),
            extended: facts.temporary(place.local).is_some_and(|t| t.extended || t.extension.is_some()),
            held_by: facts.temporary(place.local).map_or_else(Vec::new, |t| t.held_by.clone()),
            what: facts.rows.iter().flat_map(|r| &r.facts).find_map(|ev| match &ev.fact {
                Fact::TempDrop { place: p, what, .. } if p.local == place.local => Some(what.clone()), _ => None,
            }).unwrap_or_default(),
            returned_by: None, returned_by_call: None, iterator: false, for_loop_call: None, for_loop_inputs: Vec::new(), statement_scope: false, assign_desugar: false, needs_drop: true, created: false, moves: Vec::new(),
            created_at: Vec::new(),
        });
        let column = RowPlanColumn { places: std::slice::from_ref(place), synthetic: Some(place) };
        let locals = BTreeSet::from([place.local]);
        // (#2029: the moves out of the temporary that leave nothing in it
        // that needs drop, `TempMove::after`: the root's own remainder.)
        // (And where it is made: a loop's next pass makes it anew.)
        let emptied: (BTreeSet<rustc_middle::mir::Location>, BTreeSet<rustc_middle::mir::Location>) = facts.temporary(place.local)
            .filter(|_| place.projection.is_empty())
            .map(|t| (t.moves.iter().filter(|m| m.from.local == t.local && m.after == crate::facts::schema::TempValue::Empty).map(|m| m.at).collect(),
                t.created_at.iter().copied().collect()))
            .unwrap_or_default();
        let model = BodyModel::place(&name, column, &locals, samples, &by_sample, &ctx, &fork_rows,
            extra.get(&name).map_or(&[][..], Vec::as_slice), &terminals, table, function, &joins_at, &continuations, &rpo, &loop_branches, &resumes, &branch_rows, &targets, &arm_rows, &end_rows, &nesting, &returning_arms, &regions, &dominates, &after_join, &dead_points, &exit_storage_ends, &exit_paths, &inherited_ends, &arm_ends, &arm_jumps, &let_bindings, &reinit_fields, &routes, &emptied, &mut arena);
        places.insert(arena.places[model.place_ix.0 as usize].typed.clone(), model);
    }
    places.order_by(|a, b| a.name.cmp(&b.name));
    places.index = places.entries.iter().enumerate().map(|(i, p)| (arena.places[p.place_ix.0 as usize].typed.clone(), i)).collect();
    built.temporaries = temporaries;
    built.synthetic_types = synthetic_types;
}

/// Stage 13 output: off-path release notes and branch-result transfer indices.
struct FinalizedArrows {
    release_notes: Vec<ReleaseNote>,
    branch_result_transfers: BTreeSet<usize>,
}

/// Stage 13: annotates arrow records with staged-binding/branch-result metadata,
/// filters off-path release arrows into `release_notes`, coalesces duplicate records,
/// attaches branch outcomes, and deduplicates the drawn `arrows` list.
fn finalize_arrows_and_records<'a, 'tcx>(
    bctx: &BuildCtx<'a, 'tcx>,
    st: &mut BuildState<'a, 'tcx>,
    route_setup: &RouteSetup,
    routes: &Routes,
    geom: &RegionGeometry,
    built: &BuiltPlaces,
) -> FinalizedArrows {
    let tcx = bctx.tcx;
    let body = bctx.body;
    let facts = bctx.facts;
    let samples = &bctx.prep.samples[..];
    let let_bindings = &bctx.let_and_jumps.let_bindings;
    let calls = &bctx.scan.calls;
    let sample_of = &bctx.scan.sample_of;
    let continuations = &route_setup.continuations;
    let resumes = &route_setup.resumes;
    let rpo = &geom.rpo;
    let nesting = &geom.nesting;
    let exit_paths = &geom.exit_paths;
    let places_by_local = &built.places_by_local;
    let transfers = &st.transfers;
    let arrows = &mut st.arrows;
    let arrow_records = &mut st.arrow_records;
    let release_samples = &st.release_samples;
    let end_occurrences = &mut st.end_occurrences;
    let record_locs = &st.record_locs;
    let dominators = body.basic_blocks.dominators();
    let dominates = |a: rustc_middle::mir::BasicBlock, b: rustc_middle::mir::BasicBlock| dominators.dominates(a, b);
    let after_join = |at: rustc_middle::mir::Location, join: rustc_middle::mir::Location| after_join_loc(dominators, at, join);
    let mut join_regions: Vec<(rustc_hir::HirId, rustc_middle::mir::BasicBlock, rustc_middle::mir::Location)> = Vec::new();
    for switch in &facts.switches {
        let Some(branch) = switch.branch else { continue };
        let Some(join) = facts.legs.join(branch) else { continue };
        match join_regions.iter_mut().find(|(b, _, _)| *b == branch) {
            Some((_, sb, _)) if rpo[switch.edge.switch.block.index()] < rpo[sb.index()] => *sb = switch.edge.switch.block,
            Some(_) => {}
            None => join_regions.push((branch, switch.edge.switch.block, join)),
        }
    }
    let mut staged_cache: BTreeMap<rustc_middle::mir::Location, BTreeSet<Local>> = BTreeMap::new();
    let compute_staged_temps = |store: rustc_middle::mir::Location| -> BTreeSet<Local> {
        use rustc_middle::mir::Operand;
        let collect_rv = |rv: &Rvalue<'_>, out: &mut Vec<Local>| {
            let mut op = |o: &Operand<'_>| match o {
                Operand::Move(p) | Operand::Copy(p) => out.push(p.local),
                _ => {}
            };
            match rv {
                Rvalue::Use(o) | Rvalue::Cast(_, o, _) | Rvalue::UnaryOp(_, o) | Rvalue::Repeat(o, _) => op(o),
                Rvalue::BinaryOp(_, ops) => { op(&ops.0); op(&ops.1); }
                Rvalue::Aggregate(_, ops) => ops.iter().for_each(op),
                Rvalue::Ref(_, _, p) | Rvalue::RawPtr(_, p) | Rvalue::Discriminant(p) | Rvalue::CopyForDeref(p) => out.push(p.local),
                _ => {}
            }
        };
        let is_temp = |l: Local| !facts.bindings.locals.contains_key(&l);
        let mut needed = BTreeSet::new();
        let mut seed = Vec::new();
        if let Some(stmt) = body.basic_blocks[store.block].statements.get(store.statement_index) {
            if let StatementKind::Assign(a) = &stmt.kind { collect_rv(&a.1, &mut seed); }
        } else if let TerminatorKind::Call { args, .. } = &body.basic_blocks[store.block].terminator().kind {
            for arg in args.iter() {
                if let Operand::Move(p) | Operand::Copy(p) = &arg.node { seed.push(p.local); }
            }
        }
        for l in seed { if is_temp(l) { needed.insert(l); } }
        loop {
            let before = needed.len();
            for data in body.basic_blocks.iter() {
                if data.is_cleanup { continue; }
                for stmt in &data.statements {
                    let StatementKind::Assign(a) = &stmt.kind else { continue };
                    if !needed.contains(&a.0.local) { continue; }
                    let mut rhs = Vec::new();
                    collect_rv(&a.1, &mut rhs);
                    for l in rhs { if is_temp(l) { needed.insert(l); } }
                }
                if let TerminatorKind::Call { args, destination, .. } = &data.terminator().kind {
                    if needed.contains(&destination.local) {
                        for arg in args.iter() {
                            if let Operand::Move(p) | Operand::Copy(p) = &arg.node {
                                if is_temp(p.local) { needed.insert(p.local); }
                            }
                        }
                    }
                }
            }
            if needed.len() == before { break; }
        }
        needed
    };
    // S2: each store into a `let` binding's slot before the binding
    // exists, with the temporaries it reads (a borrow made into a
    // temporary and then stored, `&s` in an arm).
    let staging_stores: Vec<(BTreeSet<Local>, StagedBinding)> = body.basic_blocks.iter_enumerated().filter(|(_, d)| !d.is_cleanup)
        .flat_map(|(block, data)| (0..=data.statements.len()).map(move |statement_index| rustc_middle::mir::Location { block, statement_index }))
        .filter_map(|at| {
            let data = &body.basic_blocks[at.block];
            let lhs = match data.statements.get(at.statement_index).map(|s| &s.kind) {
                Some(StatementKind::Assign(a)) => a.0,
                Some(_) => return None,
                None => match &data.terminator().kind { TerminatorKind::Call { destination, .. } => *destination, _ => return None },
            };
            let row = tcx.row_of(body.source_info(at).span.source_callsite()).0;
            let sb = lhs.as_local().and_then(|l| let_bindings.staged(l, at, row))?;
            Some((compute_staged_temps(at), sb))
        }).collect();
    debug_assert_eq!(arrow_records.len(), record_locs.len(), "one location per arrow record");
    for (rec, loc) in arrow_records.iter_mut().zip(record_locs.iter()) {
        let Some(at) = *loc else { continue };
        let dest = match &rec.arrow {
            Arrow::Borrow { holder, .. } => holder,
            Arrow::Move { to, .. } | Arrow::Copy { to, .. } => to,
            _ => continue,
        };
        if dest.is_call() || dest.is_caller() { continue; }
        let dest_col = rec.to_places.iter().find_map(|p| facts.drawn_column(p)).map(|c| c.name.clone());
        let lhs_local = {
            let data = &body.basic_blocks[at.block];
            if let Some(stmt) = data.statements.get(at.statement_index) {
                match &stmt.kind { StatementKind::Assign(a) => Some(a.0.local), _ => None }
            } else {
                match &data.terminator().kind { TerminatorKind::Call { destination, .. } => Some(destination.local), _ => None }
            }
        };
        let Some(lhs) = lhs_local else { continue };
        // S2: a store into a `let` binding's slot before the binding exists.
        let row = match &rec.arrow { Arrow::Borrow { row, .. } | Arrow::Move { row, .. } | Arrow::Copy { row, .. } => *row, _ => continue };
        if let Some(p) = dest.place() {
            rec.preparing = let_bindings.staged(p.local, at, row).is_some();
            // A scrutinee reference or the value of a break can be made
            // into an unnamed slot before a pattern or assignment takes
            // it. Check the actual input chain of the receiving store.
            if !rec.preparing && matches!(rec.arrow, Arrow::Borrow { .. }) && lhs != p.local
                && !facts.bindings.locals.contains_key(&lhs) && rec.via.is_none() {
                rec.preparing = body.basic_blocks.iter_enumerated().filter(|(_, d)| !d.is_cleanup).any(|(block, d)|
                    d.statements.iter().enumerate().any(|(statement_index, st)| {
                        let StatementKind::Assign(a) = &st.kind else { return false };
                        if a.0.as_local() != Some(p.local) { return false; }
                        let store = rustc_middle::mir::Location { block, statement_index };
                        let Some(&finish) = facts.rows.iter().find_map(|r| r.facts.iter().any(|e| e.occurrence.at == store).then_some(&r.line)) else { return false };
                        finish > row && staged_cache.entry(store).or_insert_with(|| compute_staged_temps(store)).contains(&lhs)
                    }));
            }
        }
        let staged_binding = let_bindings.staged(lhs, at, row)
            .or_else(|| staging_stores.iter().find(|(temps, _)| temps.contains(&lhs)).map(|(_, sb)| *sb));
        // A destructuring initializer has a compiler temporary for the
        // pattern's whole value, before any individual binding exists.
        // Its pattern identity supplies the destination even when that
        // temporary has no drawn column.
        rec.staged_binding = staged_binding.filter(|sb| dest_col.is_some()
            || sb.pattern.is_some() && matches!(rec.arrow, Arrow::Move { .. } | Arrow::Copy { .. }));
        let Some(dest_col) = dest_col else { continue };
        let in_sample_branch = |branch: rustc_hir::HirId| {
            sample_of.get(&SegmentPoint::After(at)).into_iter().flatten()
                .chain(sample_of.get(&SegmentPoint::Before(at)).into_iter().flatten())
                .any(|&idx| samples[idx].leg.iter().any(|arm| arm.branch == branch))
        };
        let staged = join_regions.iter().any(|&(branch, switch_block, join_loc)| {
            let in_arm = in_sample_branch(branch)
                || (dominates(switch_block, at.block) && at.block != switch_block && !after_join(at, join_loc));
            if !in_arm { return false; }
            let Some(store) = facts.joins.get(&branch).and_then(|j| j.changes.get(&dest_col)).and_then(|c| c.result_store) else { return false };
            staged_cache.entry(store).or_insert_with(|| compute_staged_temps(store)).contains(&lhs)
        });
        if staged { rec.staged_branch_result = true; }
    }
    // (lfS, R8, K9: the same for a staged transfer into a column, by its
    // MIR occurrence's LHS: a call's destination, `_5 = String::from(..)`,
    // or an assignment's.)
    let mut branch_result_transfers = BTreeSet::new();
    for (index, t) in transfers.iter().enumerate().filter(|(_, t)| t.staged) {
        let Some(dest_col) = t.proof.store.as_ref().and_then(|p| facts.column(p)).map(|c| c.name.clone()) else { continue };
        let at = t.at;
        let data = &body.basic_blocks[at.block];
        let lhs = match data.statements.get(at.statement_index).map(|s| &s.kind) {
            Some(StatementKind::Assign(a)) => a.0.local,
            Some(_) => continue,
            None => match &data.terminator().kind { TerminatorKind::Call { destination, .. } => destination.local, _ => continue },
        };
        let in_sample_branch = |branch: rustc_hir::HirId| sample_of.get(&SegmentPoint::After(at)).into_iter().flatten()
            .chain(sample_of.get(&SegmentPoint::Before(at)).into_iter().flatten())
            .any(|&idx| samples[idx].leg.iter().any(|arm| arm.branch == branch));
        let staged = join_regions.iter().any(|&(branch, switch_block, join_loc)| {
            let in_arm = in_sample_branch(branch)
                || (dominates(switch_block, at.block) && at.block != switch_block && !after_join(at, join_loc));
            if !in_arm { return false; }
            let Some(store) = facts.joins.get(&branch).and_then(|j| j.changes.get(&dest_col)).and_then(|c| c.result_store) else { return false };
            staged_cache.entry(store).or_insert_with(|| compute_staged_temps(store)).contains(&lhs)
        });
        if staged { branch_result_transfers.insert(index); }
    }
    for (&record, &sample) in release_samples {
        arrow_records[record].release_leg = Some(leg_label(&canonical_sample_leg(
            &samples[sample], sample, &continuations, &resumes, &exit_paths, &nesting, &after_join, &routes.in_arm)));
        // (A loan that ends on a `break`'s or `continue`'s way out ends
        // where the places' boundaries put that sample: the jump's row.)
        // (A `for` loop's `None` edge only on a lender still in use at
        // the loop's end, as its boundaries are, `drawn_row`.)
        let lender_live = |row: &usize| match &arrow_records[record].arrow {
            Arrow::Release { lender: Some(l), .. } if l.place_endpoint().is_some() =>
                arrow_records[record].to_places.iter().find_map(|id| places_by_local.get(std::slice::from_ref(id))).and_then(|p| p.live.get(row)).and_then(|l| l.state.as_ref()).is_some_and(live_value),
            _ => true,
        };
        if let Some(&row) = routes.exit_rows.get(&sample).filter(|row| !routes.exhaustion_samples.contains(&sample) || lender_live(row)) {
            let old = arrow_records[record].arrow.clone();
            for a in arrows.iter_mut().filter(|a| **a == old) { set_arrow_row(a, row); }
            set_arrow_row(&mut arrow_records[record].arrow, row);
        }
    }
    // A release on an alternative CFG successor must not act on the
    // holder's selected continuation. Preserve it as an explicitly
    // conditioned lender note, instead of connecting to any same-row dot.
    let mut release_notes = Vec::new();
    let mut off_path = BTreeSet::new();
    for (index, rec) in arrow_records.iter().enumerate() {
        let Arrow::Release { holder, lender, row, .. } = &rec.arrow else { continue };
        if rec.ends.iter().any(|&i| end_occurrences[i].reason != EndReason::LoanEnds) { continue; }
        // D10 folds into a displayed lender. Holder-only HoldEnd facts
        // keep their own explanation; they do not claim a loan release.
        let Some(l) = lender else { continue };
        if l.place_endpoint().is_none() { continue; }
        let Some(leg) = &rec.release_leg else { continue };
        let ids = if holder.is_some() { &rec.from_places } else { &rec.to_places };
        let Some(place) = ids.iter().find_map(|id| places_by_local.get(std::slice::from_ref(id))) else { continue };
        let Some(live) = place.live.get(row) else { continue };
        // Canonical drawing legs can fold macro-internal branches. The
        // selected cell still identifies its exact MIR sample: retain
        // those raw edge choices when deciding whether an end belongs to it.
        let raw_different_arm = release_samples.get(&index).is_some_and(|&release| {
            let Some(CellRef::Point(point)) = place.cell_after.get(&(live.leg.clone(), *row)) else { return false };
            sample_of.get(point).filter(|found| !found.is_empty()).is_some_and(|found| found.iter().all(|&selected|
                samples[release].leg.iter().any(|arm| samples[selected].leg.iter()
                    .any(|other| arm.branch == other.branch && arm.index != other.index))))
        });
        let different_arm = leg.0.iter().any(|(branch, arm)|
            live.leg.0.iter().any(|(b, a)| b == branch && a != arm));
        // An undivided continuation (e.g. an assertion macro) also must
        // not perform an end confined to one of its internal arms.
        let continuing_trunk = !leg.is_empty() && live.leg.is_empty()
            && live.state.as_ref().is_some_and(|state| state.reference_live == Some(true)
                || holder.is_none() && (state.shared || state.mutable));
        if !raw_different_arm && !different_arm && !continuing_trunk { continue; }
        // (Task B: a release in a guarded arm's attempt, its guard's own
        // code (`{ v.push(n); v.len() > 2 }`), is on the path its mark
        // is drawn on, the guarded arm's lane, `Routes::in_arm`: not an
        // alternative successor's.)
        // (Nor one in a guarded arm's own pattern or guard code on its
        // own path, past a guard that held: the guard's binding loan
        // ending, `FakeRead(ForGuardBinding)`, before the arm's move.)
        let in_guard = release_samples.get(&index).is_some_and(|&s| routes.in_arm.get(&s)
            .is_some_and(|arms| arms.iter().any(|a| !continuations.contains(a)))
            || point_locations(samples[s].output).first().is_some_and(|&at| crate::facts::control::guarded_arm_attempt(tcx, body.location_to_hir_id(at), body.source_info(at).span)
                .is_some_and(|arm| samples[s].leg.contains(&arm))));
        if in_guard { continue; }
        release_notes.push(ReleaseNote { ends: rec.ends.clone(), body: rec.body.clone(), at: rec.at.clone(), edge: rec.edge.clone(),
            arrow: rec.arrow.clone(), leg: leg.clone(),
            condition: rec.release_condition.clone().expect("release occurrence condition"),
            holder_proven: rec.release_holder_proven });
        for &end in &rec.ends { end_occurrences[end].folded = true; }
        off_path.insert(index);
    }
    // Keep other occurrences of the same arrow, even when drawing folds
    // give the successful and alternative successors the same leg label.
    let mut index = 0;
    arrow_records.retain(|_| { let keep = !off_path.contains(&index); index += 1; keep });
    // Coalesce presentation only when the occurrence and truth conditions
    // agree. Keep every end proof; the representative loan is only an id
    // for the geometry adapter.
    let mut groups: BTreeMap<_, usize> = BTreeMap::new();
    let mut coalesced: Vec<ArrowRecord> = Vec::new();
    for rec in std::mem::take(arrow_records) {
        if let Arrow::Release { holder, lender, row, .. } = &rec.arrow {
            if let Some(end) = rec.ends.first().map(|&i| &end_occurrences[i]) {
                let values: Vec<_> = end.holders.iter().map(|h| (h.place.clone(), h.proofs.clone(), h.live, h.last_use, h.proven)).collect();
                let key = (holder.clone(), lender.clone(), *row, end.occurrence,
                    end.reason.clone(), end.kind, end.remaining.as_ref().map(|loans| loans.iter().map(|l| (l.loan, l.kind, l.holder.clone())).collect::<Vec<_>>()), end.borrowed.clone(), values,
                    (end.region_holder.clone(), end.continuing.clone(), end.fieldless.clone(), end.call_return.clone()));
                if let Some(&index) = groups.get(&key) {
                    coalesced[index].ends.extend(rec.ends);
                    continue;
                }
                groups.insert(key, coalesced.len());
            }
        }
        coalesced.push(rec);
    }
    *arrow_records = coalesced;
    // G3: a transfer only one outcome of a boolean test reaches, when a
    // transfer into the same destination is on the other outcome.
    // Compare call/macro destinations by callee/macro DefId (ignoring the
    // per-arm call-site Location so `true => drop(all)` and `false => drop(all)`
    // recognize the same destination `core::mem::drop`).
    #[derive(PartialEq, Eq)]
    enum DestTarget {
        Endpoint(Endpoint),
        Callee(rustc_hir::def_id::DefId),
        Macro(rustc_hir::def_id::DefId),
        ClosureCallee(rustc_hir::def_id::DefId),
    }
    let dest_target = |ep: &Endpoint| match ep {
        Endpoint::Call(c) => DestTarget::Callee(c.callee),
        Endpoint::CallSite(at) => match calls.get(at) {
            Some(c) if c.is_macro => c.macro_def.map_or_else(|| DestTarget::Endpoint(ep.clone()), DestTarget::Macro),
            Some(c) => c.callee.map_or_else(|| DestTarget::Endpoint(ep.clone()), DestTarget::Callee),
            None => DestTarget::Endpoint(ep.clone()),
        },
        Endpoint::ClosureCall(at) => calls.get(at).and_then(|c| c.callee)
            .map_or_else(|| DestTarget::Endpoint(ep.clone()), DestTarget::ClosureCallee),
        _ => DestTarget::Endpoint(ep.clone()),
    };
    let outcomes: Vec<_> = arrow_records.iter().map(|rec| match (&rec.arrow, &rec.effect) {
        (Arrow::Move { to, .. } | Arrow::Copy { to, .. }, Some(id)) =>
            bool_edge(tcx, body, facts, id.occurrence.at.block).map(|edge| (dest_target(to), edge)),
        _ => None,
    }).collect();
    for (rec, outcome) in arrow_records.iter_mut().zip(&outcomes) {
        let Some((to, (switch, name, value))) = outcome else { continue };
        if outcomes.iter().flatten().any(|(other, (s, _, v))| other == to && s == switch && v != value) {
            rec.condition = Some((name.clone(), *value));
        }
    }
    arrow_records.sort();
    arrow_records.dedup();
    // One drawing per equal arrow, but keep every occurrence and loan
    // behind it. A shared display row is not a loan or holder identity.
    *arrows = arrow_records.iter().map(|rec| rec.arrow.clone()).collect();
    arrows.sort();
    arrows.dedup();
    // (arrj1) One release per holder, lender, row and loan kind on the
    // drawing (a mutable and a shared loan ending together are two:
    // `refs.push((&p.0, &mut p.1))`); the records keep every loan and
    // end occurrence behind it.
    let mut seen_releases = BTreeSet::new();
    arrows.retain(|a| match a {
        Arrow::Release { holder: Some(h), lender, row, .. } =>
            seen_releases.insert((h.clone(), lender.clone(), *row, release_kind(&arrow_records, &end_occurrences, a))),
        _ => true,
    });
    FinalizedArrows {
        release_notes,
        branch_result_transfers,
    }
}

/// Stage 14a: assigns canonical legs to `end_occurrences`, links ends to place
/// boundaries and arrow records, dumps `RV3_ARROW_DUMP` if enabled, emits boundary
/// effects, attaches arrow edges, and counts unresolved endpoints.
fn attach_ends_and_boundary_effects<'a, 'tcx>(
    bctx: &BuildCtx<'a, 'tcx>,
    st: &mut BuildState<'a, 'tcx>,
    route_setup: &RouteSetup,
    routes: &Routes,
    geom: &RegionGeometry,
    built: &mut BuiltPlaces,
    element_sources: &BTreeSet<PlaceId>,
    release_notes: &[ReleaseNote],
) {
    let tcx = bctx.tcx;
    let body = bctx.body;
    let facts = bctx.facts;
    let function = bctx.function;
    let samples = &bctx.prep.samples[..];
    let flow = &bctx.prep.flow;
    let calls = &bctx.scan.calls;
    let written_calls = &bctx.scan.written_calls;
    let sample_of = &bctx.scan.sample_of;
    let continuations = &route_setup.continuations;
    let resumes = &route_setup.resumes;
    let nesting = &geom.nesting;
    let exit_paths = &geom.exit_paths;
    let transfers = &st.transfers;
    let end_occurrences = &mut st.end_occurrences;
    let arrow_records = &mut st.arrow_records;
    let arrows = &mut st.arrows;
    let ctx = &st.ctx;
    let mut effects = &mut st.effects;
    let writes = &mut st.writes;
    let arena = &mut built.arena;
    let places = &mut built.places;
    let places_by_local = &mut built.places_by_local;
    let places_by_locals = &mut built.places_by_locals;
    let identity = &mut built.identity;
    let dominators = body.basic_blocks.dominators();
    let after_join = |at: rustc_middle::mir::Location, join: rustc_middle::mir::Location| after_join_loc(dominators, at, join);
    for end in end_occurrences.iter_mut() {
        let leg = canonical_sample_leg(&samples[end.sample], end.sample,
            &continuations, &resumes, &exit_paths, &nesting, &after_join, &routes.in_arm);
        end.leg = leg_label(&leg);
        // A canonical display leg may include a test from the last
        // loop body. On the iterator's None edge that test cannot run
        // on this visit. Name the desugared break instead.
        if let Some(id) = end.occurrence.successor.and_then(|to| crate::facts::iterator_exhaustion(tcx, body, to)) {
            // The caller's reference continues past the loop. Its
            // separate last-use statement already merges the exits.
            if !end.why.iter().any(|w| matches!(w, crate::facts::draw_model::EndWhy::Exhausted(_)))
                && !bctx.table.loop_long_loans(function).contains(&end.loan)
                && bctx.table.loan(function, end.loan).is_some_and(|l| l.source != crate::facts::schema::LoanSource::Caller)
                && leg.iter().any(|arm| tcx.hir_parent_iter(arm.branch).any(|(parent, _)| parent == id))
                && matches!(body[end.occurrence.at.block].terminator().kind, rustc_middle::mir::TerminatorKind::FalseEdge { .. }) {
                end.path = Some(PathId { branch: crate::facts::draw_model::branch_key(id), arm: 1,
                    kind: PathKind::IteratorExhausted, words: None });
            }
        }
        // (G3: an end not on a switch edge, in an arm that shares its
        // row with a sibling, is on its innermost written arm's path.)
        if end.path.is_none() && end.qualify_path {
            end.path = leg.iter().rev().find_map(|&arm| release_ends::arm_path(tcx, arm));
        }
    }
    // Preserve MIR order within each boundary, including distinct ends
    // that happen to have identical display coordinates.
    for place in places.values_mut().chain(places_by_local.values_mut()).chain(places_by_locals.values_mut()) {
        // (lfT, R5: a reference column whose referent's field is a loan's
        // lender, `self.n` captured by `find`'s closure through `self`:
        // the loan's end on this column's sample is an effect on it, its
        // mark, though no other fact acts there. The renderer states a
        // field reached through a reference on the reference's column.)
        let reference = place.locals.iter().any(|l| body.local_decls[*l].ty.is_ref());
        for boundary in &mut place.boundaries {
            boundary.ends = end_occurrences.iter().enumerate().filter(|(_, end)|
                boundary.sample == Some(end.sample)).map(|(i, _)| i).collect();
            boundary.ends.sort_by_key(|&i| end_occurrences[i].order);
            if reference && boundary.effects.is_empty() && boundary.selection.is_dot() && boundary.ends.iter().any(|&i| {
                let end = &end_occurrences[i];
                end.reason == EndReason::LoanEnds && matches!(&end.lender, Some(Lender::Column(l))
                    if l.place().is_some_and(|l| arena.places[place.place_ix.0 as usize].typed.iter().any(|p| p != l && p.contains(l))))
            }) {
                boundary.effects.insert(EffectKind::BorrowEnd);
            }
        }
    }
    // A late loan end does not erase the holder's true last-use mark.
    // Place that mark at the MIR read, on the read's own sample/leg;
    // the lender-only occurrence remains on its later edge.
    for (id, end) in end_occurrences.iter().enumerate() {
        // (r57k2: not a read after which a borrow of the holder itself
        // still reads its reference, `let rd2 = &rd;`, `lent_itself_after`:
        // no last use there.)
        for holder in end.holders.iter().filter(|h| !h.live && !h.contained_reference && !h.lent_itself_after) {
            let Some(at) = holder.last_at else { continue };
            let Some(row) = holder.last_use else { continue };
            let point = SegmentPoint::After(at);
            let Some(found) = sample_of.get(&point).or_else(|| sample_of.get(&SegmentPoint::Before(at))) else { continue };
            // The same read can be sampled along multiple outgoing
            // routes. Only a route compatible with this end counts.
            for &sample in found {
                if samples[sample].leg.iter().any(|arm| samples[end.sample].leg.iter()
                    .any(|other| arm.branch == other.branch && arm.index != other.index)) { continue; }
                let leg = leg_label(&canonical_sample_leg(&samples[sample], sample,
                    &continuations, &resumes, &exit_paths, &nesting, &after_join, &routes.in_arm));
                let holder_models: BTreeSet<_> = arena.places.iter().enumerate()
                    .filter_map(|(i, p)| p.typed.contains(&holder.place.id()).then_some(i)).collect();
                for place in places.values_mut().chain(places_by_local.values_mut()).chain(places_by_locals.values_mut())
                    .filter(|p| holder_models.contains(&(p.place_ix.0 as usize))) {
                    if let Some(boundary) = place.boundaries.iter_mut().find(|b| b.at == Some(at) && b.leg == leg) {
                        if !boundary.last_uses.contains(&id) { boundary.last_uses.push(id); }
                    } else {
                        let route = arena.route(samples[sample].leg.iter().map(arm_id).collect(), &leg);
                        let site = arena.site(place.place_ix, SiteOrigin::Mir { sample, point: samples[sample].output, phase: Phase::Output },
                            route, row, None, None, Vec::new());
                        let boundary = ModelBoundary { sample: Some(sample), last_uses: vec![id], row, leg: leg.clone(),
                            attachment: Some(Attachment::LivenessEnd), at: Some(at), point: Some(samples[sample].output), sites: vec![site], ..Default::default() };
                        place.push_late_boundary(boundary);
                    }
                }
            }
        }
    }
    // The live endpoint's own dot states the end (G4: the release arrow
    // starts there). A holder column with no boundary at the end's
    // sample (a projected holder `copy.0`, or `c` read only through
    // `c.x`: the effects are on other places) takes it at the read that
    // made it the endpoint, on that read's own sample.
    for (id, end) in end_occurrences.iter().enumerate() {
        let EndEndpoint::Holder(endpoint) = &end.endpoint else { continue };
        let Some(at) = end.holders.iter().find(|h| &h.place == endpoint).and_then(|h| h.last_at) else { continue };
        let effect = if end.hold_end { EffectKind::HoldEnd } else { EffectKind::BorrowEnd };
        let holder_models: BTreeSet<_> = arena.places.iter().enumerate()
            .filter_map(|(i, p)| p.typed.contains(&endpoint.id()).then_some(i)).collect();
        let holder = |p: &PlaceModel| holder_models.contains(&(p.place_ix.0 as usize));
        if places.values().chain(places_by_local.values()).chain(places_by_locals.values()).filter(|p| holder(p))
            .any(|p| p.boundaries.iter().any(|b| b.ends.contains(&id))) { continue; }
        let Some(found) = sample_of.get(&SegmentPoint::After(at)).or_else(|| sample_of.get(&SegmentPoint::Before(at))) else { continue };
        let Some(&sample) = found.iter().find(|&&s| samples[s].row == end.row && !samples[s].leg.iter().any(|arm|
            samples[end.sample].leg.iter().any(|other| arm.branch == other.branch && arm.index != other.index))) else { continue };
        let leg = leg_label(&canonical_sample_leg(&samples[sample], sample,
            &continuations, &resumes, &exit_paths, &nesting, &after_join, &routes.in_arm));
        for place in places.values_mut().chain(places_by_local.values_mut()).chain(places_by_locals.values_mut()).filter(|p| holder(p)) {
            if let Some(boundary) = place.boundaries.iter_mut().find(|b| b.at == Some(at) && b.row == end.row && b.leg == leg) {
                boundary.ends.push(id);
                boundary.effects.insert(effect);
            } else {
                let route = arena.route(samples[sample].leg.iter().map(arm_id).collect(), &leg);
                let site = arena.site(place.place_ix, SiteOrigin::Mir { sample, point: samples[sample].output, phase: Phase::Output },
                    route, end.row, None, None, Vec::new());
                let boundary = ModelBoundary { sample: Some(sample), ends: vec![id], row: end.row, leg: leg.clone(),
                    at: Some(at), effects: BTreeSet::from([effect]), point: Some(samples[sample].output), sites: vec![site], ..Default::default() };
                place.push_late_boundary(boundary);
            }
        }
    }
    // txp2: a loan's end that no holder states (`LenderOnly`: a call's own
    // borrow ending when the call returns, `println!("{}", b.age)` with `b`
    // a Box, `r.name` through a reference `r`; an indexing's borrow ending
    // once its element is read, `v[0]` in `fn first(v: &Vec<&String>)`) is
    // an effect on each column whose place contains the borrowed one (`b`
    // for `(*b).1`, `p` for `(*p).a`, `rows` for `*rows`): its mark on the
    // end's row and path states it. Its sample is the call's return edge,
    // where such a column often has no boundary of its own (or one with no
    // effect), so the end was stated nowhere. Never a new mark; the
    // renderer states it on the deepest drawn column only.
    // (Which column's marks state which end before this pass: a boundary
    // with the end and an end effect. Taken first, so an end this pass
    // states on a boundary that also carries a sibling end, `b2.x` and
    // `b2.s` of one `println!`, leaves the sibling to this pass too.)
    let stated_before: BTreeSet<(u32, usize)> = places.values().chain(places_by_local.values()).chain(places_by_locals.values())
        .flat_map(|p| p.boundaries.iter().filter(|b| b.effects.contains(&EffectKind::BorrowEnd) || b.effects.contains(&EffectKind::HoldEnd))
            .flat_map(move |b| b.ends.iter().map(move |&i| (p.place_ix.0, i)))).collect();
    for (id, end) in end_occurrences.iter().enumerate() {
        if end.reason != EndReason::LoanEnds || !matches!(end.endpoint, EndEndpoint::LenderOnly) || end.folded { continue; }
        // (txfix8 item 1: not a copy of a reference passed by value,
        // `Box::new(rx)`: that call borrowed nothing, so no end is its.)
        if facts.loans.iter().any(|l| l.loan == end.loan && l.by_value_argument) { continue; }
        // (The place lent: a `Lender::Deref` is the reference, its loan of
        // what that points to, `*rows`.)
        let Some(mut lent) = end.lender.as_ref().and_then(Lender::place_endpoint).and_then(Endpoint::place).cloned() else { continue };
        if matches!(end.lender, Some(Lender::Deref(_))) { lent.projection.push(crate::facts::schema::EndProjection::Deref); }
        // (An end no boundary carries is D53's: its statement, "The shared
        // borrow of the data behind r that read took ends when read
        // returns", where a call's return ends it. Only one that some mark
        // carries without stating it, or that no call's return ends, here.)
        let carried = places.values().chain(places_by_local.values()).chain(places_by_locals.values())
            .any(|p| p.boundaries.iter().any(|b| b.ends.contains(&id)));
        if !carried && end.call_return.is_some() { continue; }
        // (Reached from the column through its Box or reference, then by
        // fields: `(*b).1`, `(*p).0`, `*rows`, `***c`. Not a field of the
        // column's own value, `t.0` of a tuple, whose column states it;
        // nor through a reference stored in a field, `*(*p).r`, which the
        // column's lend words otherwise.)
        let reached = |t: &PlaceId| t.contains(&lent) && {
            let rel = &lent.projection[t.projection.len()..];
            matches!(rel.first(), Some(crate::facts::schema::EndProjection::Deref))
                && !rel.iter().skip_while(|e| matches!(e, crate::facts::schema::EndProjection::Deref)).any(|e| matches!(e, crate::facts::schema::EndProjection::Deref))
        };
        let lends: BTreeSet<usize> = arena.places.iter().enumerate()
            .filter(|(_, p)| p.typed.iter().any(reached)).map(|(i, _)| i).collect();
        for place in places.values_mut().chain(places_by_local.values_mut()).chain(places_by_locals.values_mut())
            .filter(|p| lends.contains(&(p.place_ix.0 as usize))) {
            if stated_before.contains(&(place.place_ix.0, id)) { continue; }
            let on_row = |b: &ModelBoundary| b.row == end.row && b.leg == end.leg && b.selection.is_dot();
            // (Only where the column already has a mark on that row and
            // path, made by an effect of its own or a change of its drawn
            // state: never a new dot.)
            if !place.boundaries.iter().any(|b| on_row(b) && (!b.effects.is_empty() || b.changed)) { continue; }
            // (Nor past the line's end: a reference no longer in use there,
            // `v` of `for x in v.iter()…collect()` on collect's row, has no
            // line to carry a mark.)
            if !place.legs.get(&end.leg).is_some_and(|iv| iv.iter().any(|i| i.from <= end.row && end.row <= i.to && i.state.reference_live != Some(false))) { continue; }
            // (Its boundary at the end's sample, else its latest on the row.)
            let at = place.boundaries.iter().position(|b| on_row(b) && b.ends.contains(&id))
                .or_else(|| place.boundaries.iter().rposition(on_row));
            if let Some(boundary) = at.map(|i| &mut place.boundaries[i]) {
                if !boundary.ends.contains(&id) { boundary.ends.push(id); }
                if !boundary.lender_ends.contains(&id) { boundary.lender_ends.push(id); }
                if !boundary.effects.contains(&EffectKind::BorrowEnd) && !boundary.effects.contains(&EffectKind::HoldEnd) { boundary.lender_effect = true; }
                boundary.effects.insert(EffectKind::BorrowEnd);
            }
        }
    }
    writes.sort();
    writes.dedup();
    if debug().arrow_dump {
        for end in end_occurrences.iter() {
            if let Ok(json) = serde_json::to_string(end) { eprintln!("END {json}"); }
        }
        for rec in arrow_records.iter() {
            if let Ok(json) = serde_json::to_string(rec) { eprintln!("ARROW {json}"); }
        }
        for note in release_notes {
            if let Ok(json) = serde_json::to_string(note) { eprintln!("RELEASE_NOTE {json}"); }
        }
    }
    // Boundaries the model adds with no fact of their own: the storage
    // end and function exit that end a place (D9: a Copy value's or a
    // reference's scope end, with no drop), a receipt, a liveness end.
    let (fn_hir, fn_ancestors) = (hir_label(tcx.local_def_id_to_hir_id(function.body.expect_local())), Vec::new());
    for place in places.values() {
        let name = &place.name;
        for &(row, at) in &place.borrow_receipts {
            let (hir, ancestors) = bctx.label_of(at);
            push_effect(&mut effects, ModelEffect { place: name.clone(), kind: "Borrow", row, hir, ancestors });
        }
        for boundary in place.boundaries.iter().filter(|b| !b.unbound) {
            let kind = match (boundary.structure, boundary.attachment) {
                ("fn_exit", _) => "ScopeEnd",
                ("fn_entry" | "fn_entry_field", _) => "Init",
                (_, Some(Attachment::Receipt)) => "Init",
                (_, Some(Attachment::LivenessEnd)) => "HolderEnd",
                _ if boundary.effects.contains(&EffectKind::StorageDead) => "ScopeEnd",
                _ => continue,
            };
            let (hir, ancestors) = boundary.at.map_or_else(|| (fn_hir.clone(), fn_ancestors.clone()), |at| bctx.label_of(at));
            push_effect(&mut effects, ModelEffect { place: name.clone(), kind, row: boundary.row, hir, ancestors });
        }
    }
    identity.effects = ctx.ids.len();
    for (id, edge, _) in &ctx.ids {
        match id.slot {
            EffectSlot::Place(_) => identity.with_place += 1,
            EffectSlot::Loan(_) => identity.with_loan += 1,
            _ => identity.untyped += 1,
        }
        if id.occurrence.successor.is_some() { identity.with_edge += 1; }
        if *edge == EdgeKind::CheckedOnly { identity.checked_only += 1; }
        if *edge == EdgeKind::Cleanup { identity.cleanup += 1; }
    }
    let attached: BTreeSet<&EffectId> = places.values().chain(places_by_local.values())
        .flat_map(|p| p.occurrences.values().flatten()).filter(|o| o.before.is_some() && o.after.is_some()).map(|o| &o.id).collect();
    identity.with_cells = ctx.ids.iter().filter(|(id, _, _)| attached.contains(id)).count();
    identity.without_cells = identity.effects - identity.with_cells;
    identity.structural_boundaries = places.values().flat_map(|p| &p.boundaries)
        .filter(|b| !b.effects.is_empty() && b.occurrences.is_empty() && b.at.is_none()).count();
    identity.arrows = arrow_records.len();
    identity.arrows_with_effect = arrow_records.iter().filter(|r| r.effect.is_some()).count();
    identity.call_parts = arrow_records.iter().filter(|r| r.call_result.is_some()).count();
    identity.call_parts_described = arrow_records.iter().filter(|r| r.call_result.as_ref().is_some_and(|c| c.part.is_some())).count();
    identity.alternatives = arrow_records.iter().filter(|r| r.alternative.is_some()).count();
    // (bk1 lost arrows: a copy or move whose source is a desugaring's
    // intermediate, the implicit `index` of `let first = v[0]` or the
    // `?`'s `val` of `let n = s.parse()?`, is drawn from what the
    // model's transfer for that store names as its source: the indexed
    // column (`v[0]` of `v`), or the call that produced the value (the
    // `Ok` payload of what `s.parse` returns). D13 folds the
    // desugaring's calls, not the transfer the student wrote.)
    for i in 0..arrow_records.len() {
        let (from, to, row, copy) = match &arrow_records[i].arrow {
            Arrow::Copy { from, to, row } => (from.clone(), to.clone(), *row, true),
            Arrow::Move { from, to, row } => (from.clone(), to.clone(), *row, false),
            _ => continue,
        };
        if !arrow_records[i].from_places.is_empty() || arrow_records[i].to_places.is_empty() { continue; }
        let index = arrow_records[i].from_protocol == Some("index")
            || from.call_at().and_then(|at| calls.get(&at)).is_some_and(|c| c.operator && c.name == "[]");
        if !index && (arrow_records[i].from_call.is_some() || arrow_records[i].call.is_some()) { continue; }
        let Some(at) = arrow_records[i].at.clone() else { continue };
        // A single aggregate store can receive several call results.
        // Match the transported MIR place as well as its destination;
        // the first transfer into the same column may be another operand.
        let rec = &arrow_records[i];
        let Some(source) = rec.source_place.as_ref() else { continue };
        let Some(t) = transfers.iter().find(|t| t.at == at
            && t.proof.source.as_ref().and_then(|p| mir_place(tcx, body, p))
                .map(|p| bctx.source_place(p, t.at)).as_ref() == Some(source)
            && t.proof.store.as_ref().is_some_and(|p|
                rec.destination_place.as_ref() == Some(p) || rec.to_places.contains(p))
            && t.how == if copy { "copy" } else { "move" }) else { continue };
        let (new_from, from_call, edge) = if index {
            // Follow the MIR read through the standard Index result to
            // its receiver. A custom Index implementation proves no
            // relationship to that receiver's contents.
            let location = t.at;
            let Some(StatementKind::Assign(assign)) = body[location.block].statements.get(location.statement_index).map(|s| &s.kind) else { continue };
            let Rvalue::Use(operand) = &assign.1 else { continue };
            let source = operand.place().and_then(|p| referent_place(tcx, body, &flow, p, location));
            let Some(source) = source else { continue };
            let Some(column) = facts.drawn_column(&PlaceId::new(tcx, source)) else { continue };
            arrow_records[i].from_places = vec![column.place.clone()];
            (Endpoint::Place(column.place.clone()), None, None)
        } else {
            // (The call that produced the value, as the transfer's
            // producer names its MIR location.)
            let Some(producer) = t.producer.as_ref() else { continue };
            let block = producer.block;
            if *producer != body.terminator_loc(block) { continue; }
            let data = &body[block];
            let TerminatorKind::Call { func, fn_span, target: Some(target), .. } = &data.terminator().kind else { continue };
            if !written_calls.contains_key(producer) { continue; }
            let Some(callee) = callee_name(tcx, func, *fn_span) else { continue };
            (bctx.call_endpoint(*producer), Some(callee), Some(MirEdge { from: body.terminator_loc(block), to: target.start_location() }))
        };
        let arrow = if copy { Arrow::Copy { from: new_from, to: to.clone(), row } } else { Arrow::Move { from: new_from, to: to.clone(), row } };
        if arrows.contains(&arrow) { continue; }
        if let Some(k) = arrows.iter().position(|a| *a == arrow_records[i].arrow) {
            if arrow_records.iter().filter(|r| r.arrow == arrow_records[i].arrow).count() == 1 { arrows[k] = arrow.clone(); }
            else { arrows.push(arrow.clone()); }
        }
        let rec = &mut arrow_records[i];
        rec.arrow = arrow;
        rec.projected = true;
        rec.payload_label = Some(t.source_phrase.clone());
        rec.from_protocol = None;
        rec.protocol = None;
        rec.call = from_call.clone();
        rec.from_call = from_call;
        // (No call's result is transferred from an indexed column: the
        // element is read in place, `*index(&v, 0)`.)
        rec.call_result = if index { None } else {
            rec.source_place.as_ref().and_then(|p| mir_place(tcx, body, p))
                .and_then(|p| traced_call(tcx, body, facts, &flow, p, t.at, None))
                .filter(|c| t.producer == Some(c.at))
                .map(|c| c.origin)
        };
        rec.edge = edge;
    }
    let displayed = |ep: &Endpoint| match ep {
        Endpoint::Call(_) | Endpoint::CallSite(_) | Endpoint::ClosureCall(_) | Endpoint::Caller => true,
        Endpoint::Place(p) => facts.columns.iter().any(|c| c.place == *p)
            || ep.deref_base().is_some_and(|b| facts.columns.iter().any(|c| c.place == b)),
        Endpoint::Temporary(p) => element_sources.contains(p),
        _ => false,
    };
    identity.endpoints_unresolved = arrow_records.iter().filter(|r| match &r.arrow {
        Arrow::Move { from, to, .. } | Arrow::Copy { from, to, .. } => !(displayed(from) || r.from_call.is_some() || r.call.is_some()) || !displayed(to),
        Arrow::Borrow { lender, holder, .. } => !displayed(lender) || !displayed(holder),
        Arrow::Return { from, .. } => !(displayed(from) || r.from_call.is_some()),
        Arrow::Release { holder, .. } => holder.as_ref().and_then(Endpoint::place).is_some_and(|h| !facts.columns.iter().any(|c| c.place == *h)),
    }).count();
}

// Restrict a definite future store to a unique normal continuation.
// A branch, early return or cycle leaves the store conditional.
fn straight_to_store(body: &Body<'_>, issue: Option<Location>, store: Location) -> bool {
    let Some(mut pos) = issue else { return false };
    let mut visited = BTreeSet::new();
    while pos.block != store.block {
        if !visited.insert(pos.block) { return false; }
        let next = super::exec::real_successors(body, pos.block);
        let [block] = next.as_slice() else { return false };
        pos = Location { block: *block, statement_index: 0 };
    }
    pos.statement_index <= store.statement_index
}

/// Stage 14b: computes per-site reaching definitions, source/destination store chains,
/// arrow instances, transfer inventory, and place wording, then assembles the final `BodyModel`.
#[allow(clippy::too_many_arguments)]
fn collect_source_stores_and_assemble_model<'a, 'tcx>(
    bctx: BuildCtx<'a, 'tcx>,
    st: BuildState<'a, 'tcx>,
    route_setup: RouteSetup,
    routes: Routes,
    loop_heads: BTreeMap<BranchId, (usize, usize)>,
    geom: RegionGeometry,
    exit_plan: ExitPlan,
    built: BuiltPlaces,
    finalized: FinalizedArrows,
) -> BodyModel {
    let BuildCtx {
        tcx, body, facts, function, binding_cache,
        prep: BuildPrep {
            body_exec: _, return_paths, flow,
            constructions, transfer_exemptions, ..
        },
        let_and_jumps: LetBindingsAndJumps { let_bindings, .. },
        scan: CallAndMacroScan {
            runs, typing_env, return_is_unit, return_is_copy, body_name: _, body_id,
            calls, rc_calls, written_calls, chained_methods, result_types, statics, macro_site_at, ..
        },
        ..
    } = bctx;
    let ret_ty = tcx.erase_and_anonymize_regions(body.return_ty());
    let BuildState {
        mut transfers, stored_through, tied_only, coverage, reborrow_kills,
        arrows, mut arrow_records, end_occurrences, ctx, effects,
        mut drop_records, writes, owner_writes, payload_borrows, ..
    } = st;
    let RouteSetup { fork_rows, params, loop_branches, continuations, .. } = route_setup;
    let RegionGeometry { rpo, branch_rows, .. } = geom;
    let ExitPlan { exec_order, exit_points, .. } = exit_plan;
    let BuiltPlaces {
        mut arena, places, places_by_local, places_by_locals,
        identity, temporaries, synthetic_types,
    } = built;
    let FinalizedArrows { release_notes, branch_result_transfers } = finalized;
    // Task A: each registered place's typed MIR places, and each site's
    // value (the definitions reaching its place at its MIR point).
    for i in 0..arena.sites.len() {
        let site = &arena.sites[i];
        let point = match site.after.or(site.before) {
            Some(CellRef::Point(p)) => Some(p),
            _ => arena.point(site.id),
        };
        let Some(point) = point else { continue };
        let place = site.place;
        let mut definitions: Result<Vec<sites::DefinitionId>, &'static str> = Ok(Vec::new());
        for typed in &arena.places[place.0 as usize].typed {
            let Some(mir) = mir_place(tcx, body, typed) else { definitions = Err("no MIR place"); break };
            let at = point_locations(point).first().copied().unwrap_or(rustc_middle::mir::Location::START);
            match flow.at(at).definitions_at(mir, point) {
                Ok(defs) => if let Ok(all) = definitions.as_mut() {
                    all.extend(defs.into_iter().map(|(at, kind)| sites::DefinitionId { at, kind }));
                },
                Err(_) => { definitions = Err("no reaching definition"); break }
            }
        }
        if let Ok(all) = definitions.as_mut() { all.sort(); all.dedup(); }
        arena.sites[i].value = Some(sites::ValueId { place, definitions });
    }
    if debug().site_dump {
        eprintln!("RV3_SITE_DUMP {}:{} {}", function.body.index.as_u32(), tcx.def_path_str(function.body), serde_json::to_string(&arena).unwrap_or_default());
    }
    // Task E: each record's source stores (`ArrowRecord::source_stores`):
    // the value its operand reads (a call's own operand for an operand
    // effect, else every one), traced to the displayed bindings.
    // (Each store into a binding or through a reference, with the
    // stores its value was carried by.)
    let mut stores: Vec<(Location, BTreeSet<Location>)> = Vec::new();
    for (block, data) in body.basic_blocks.iter_enumerated().filter(|(b, _)| runs.contains(b)) {
        for (i, stmt) in data.statements.iter().enumerate() {
            let StatementKind::Assign(assign) = &stmt.kind else { continue };
            if assign.0.projection.is_empty() && !flow.displayed.contains(&assign.0.local) { continue; }
            let at = rustc_middle::mir::Location { block, statement_index: i };
            let read = match &assign.1 {
                Rvalue::Use(rustc_middle::mir::Operand::Move(p) | rustc_middle::mir::Operand::Copy(p)) | Rvalue::CopyForDeref(p) => Some(*p),
                _ => None,
            };
            let mut via: BTreeSet<Location> = read.into_iter().flat_map(|p| flow.flow.value(p, at, crate::facts::flow::Stop::At(&flow.displayed)).alternatives)
                .flat_map(|alt| alt.via).collect();
            via.insert(at);
            stores.push((at, via));
        }
    }
    for rec in &mut arrow_records {
        if let Some(at) = rec.at.clone() {
            for (store, via) in &stores {
                if via.contains(&at) && !rec.destination_stores.contains(store) { rec.destination_stores.push(store.clone()); }
            }
        }
        let Some(at) = rec.at else { continue };
        let data = &body.basic_blocks[at.block];
        let read: Vec<Place<'_>> = match data.statements.get(at.statement_index) {
            Some(_) => transfer_at(body, at).map(|(p, _)| p).into_iter().collect(),
            None => match &data.terminator().kind {
                TerminatorKind::Call { args, .. } => {
                    let only = rec.effect.as_ref().and_then(|e| match e.slot { EffectSlot::Operand(i) => Some(i), _ => None });
                    args.iter().enumerate().filter(|(i, _)| only.is_none_or(|o| o == *i)).filter_map(|(_, a)| a.node.place()).collect()
                }
                _ => Vec::new(),
            },
        };
        // (A reborrow, `&mut (*_2)`, reads the reference it goes
        // through: that reference's stores and the borrows it was
        // made through, and, for a reference a call returns, the
        // stores of the call's arguments it can come from.)
        let mut stores: Vec<rustc_middle::mir::Location> = Vec::new();
        let push = |l: rustc_middle::mir::Location, stores: &mut Vec<rustc_middle::mir::Location>| if !stores.contains(&l) { stores.push(l); };
        for place in read {
            let base = place.projection.iter().position(|e| matches!(e, rustc_middle::mir::ProjectionElem::Deref))
                .map(|k| Place { local: place.local, projection: tcx.mk_place_elems(&place.projection[..k]) });
            for read in std::iter::once(place).chain(base) {
                for alt in flow.flow.value(read, at, crate::facts::flow::Stop::At(&flow.displayed)).alternatives {
                    for &v in alt.via.iter().chain(&alt.through) { push(v, &mut stores); }
                    let Some(call) = alt.origin.call() else { continue };
                    let TerminatorKind::Call { args, .. } = &body[call.block].terminator().kind else { continue };
                    for arg in args.iter().filter_map(|a| a.node.place()) {
                        for alt in flow.flow.value(arg, call, crate::facts::flow::Stop::At(&flow.displayed)).alternatives {
                            for &v in alt.via.iter().chain(&alt.through) { push(v, &mut stores); }
                        }
                    }
                }
            }
        }
        rec.source_stores = stores;
    }
    let effect_ids: Vec<(EffectId, EdgeKind)> = ctx.ids.iter().map(|(id, edge, _)| (id.clone(), *edge)).collect();
    let arrow_instances = arrow_instances(body, &arrows, &arrow_records, &end_occurrences, &effect_ids, &rpo);
    let record_exec = arrow_records.iter().map(|r| r.at
        .map(|l| (rpo.get(l.block.index()).copied().unwrap_or(usize::MAX), l.statement_index))).collect();
    let record_apart = records_apart(body, &arrow_records);
    if debug().instance_dump {
        for i in &arrow_instances {
            let ats: Vec<_> = i.records.iter().map(|&r| (arrow_records[r].at.clone(), arrow_records[r].from_call.clone(), arrow_records[r].destination_part.clone())).collect();
            eprintln!("RV3_INSTANCE {} {:?} {}/{} {ats:?}", tcx.def_path_str(function.body), arrows[i.arrow], i.slot, i.of);
        }
    }
    let rows = facts.rows.iter().map(|row| row.line);
    // D53: every runtime transfer, typed; a compiler temporary's
    // destination by where the MIR takes the value.
    let param_arrivals = transfer_census::param_arrivals(tcx, body, facts);
    let loan_kind_of = |loan: usize| facts.loans.iter().find(|info| info.loan == loan).map(|info| crate::facts::semantics::LoanKind::from(info.kind));
    let mut transfer_inventory: Vec<_> = facts.rows.iter().flat_map(|row| row.facts.iter()
        .filter(|ev| matches!(ev.fact, Fact::Move { .. } | Fact::Copy { .. } | Fact::Borrow { .. } | Fact::BorrowEnd { .. }))
        .filter_map(|ev| {
            let (from, to, how, loan_kind) = match &ev.fact {
                Fact::Move { path, to, .. } => (path.clone(), to.clone(), "move", None),
                Fact::Copy { path, to, .. } => (path.clone(), to.clone(), "copy", None),
                Fact::Borrow { lender, holder, kind, .. } => (lender.clone(), holder.clone(), "borrow", Some(crate::facts::semantics::LoanKind::from(*kind))),
                Fact::BorrowEnd { loan, lender, holder, .. } => (lender.clone(), holder.clone(), "end", loan_kind_of(*loan)),
                _ => return None,
            };
            let consumer = (how != "end").then(|| transfer_census::consumer(tcx, body, &statics, &facts.bindings.locals, ev.occurrence.at)).flatten();
            Some(InventoryTransfer { row: row.line, from, to, how, loan_kind, id: EffectId {
                body: body_id.clone(), occurrence: ev.occurrence,
                slot: effect_slot(tcx, body, facts, ev, &body_id), role: EffectKind::of(&ev.fact),
            }, runs: runs.contains(&ev.occurrence.at.block) && !body[ev.occurrence.at.block].is_cleanup, consumer })
        })).collect();
    // (A part of a parameter a pattern binds: its Init, from the caller.)
    for row in &facts.rows {
        for ev in row.facts.iter().filter(|ev| matches!(ev.fact, Fact::Init { .. })) {
            let Fact::Init { path, .. } = &ev.fact else { continue };
            if !param_arrivals.iter().any(|a| a.at == ev.occurrence.at) { continue; }
            transfer_inventory.push(InventoryTransfer { row: row.line, from: "the caller".to_owned(), to: path.clone(), how: "param", loan_kind: None,
                id: EffectId { body: body_id.clone(), occurrence: ev.occurrence, slot: effect_slot(tcx, body, facts, ev, &body_id), role: EffectKind::Init },
                runs: true, consumer: None });
        }
    }
    for transfer in transfers.iter_mut().filter(|t| t.source_side) {
        transfer.proof.effects = transfer_inventory.iter().filter(|InventoryTransfer { id, .. }| id.occurrence.at == transfer.at
            && match &id.slot {
                EffectSlot::Place(p) => transfer.proof.source.as_ref() == Some(p)
                    && matches!(id.role, EffectKind::Move | EffectKind::Copy),
                EffectSlot::Loan(l) => matches!(transfer.how, "shared" | "mut") && id.role == EffectKind::Borrow
                    && facts.loans.iter().any(|info| info.loan == l.loan && info.issue == Some(transfer.at)),
                _ => false,
            }).map(|t| t.id.clone()).collect();
    }
    // fubatch3 item 2: a transport after a `loop` runs once the loop has
    // ended, whichever pass's `break` ended it: the loop's arm that goes
    // on after it (`continuations`, the `if i == n { break; }` arm) is
    // not its path there, though the raw leg of its sample still names
    // that arm. Code after `loop { if i == n { break; } … } out` was
    // said "On the If path: out is returned". (Only past the loop
    // expression the arm's branch is in: on the arm's own code, before
    // its `break`, it is still that arm's path.)
    for transfer in transfers.iter_mut() {
        let at_span = body.source_info(transfer.at).span.source_callsite();
        transfer.leg.0.retain(|(key, index)| !continuations.iter().any(|arm| branch_key(arm.branch) == *key && arm.index == *index && {
            let branch = tcx.hir_span(arm.branch).source_callsite();
            routes.loops.iter().filter(|lp| lp.span.contains(branch))
                .min_by_key(|lp| lp.span.hi() - lp.span.lo())
                .is_some_and(|lp| !lp.span.contains(at_span))
        }));
    }
    tell_temporaries_apart(body, facts, &mut drop_records);
    let mut place_phrases: BTreeMap<PlaceId, place_wording::PlacePhrase> = facts.loans.iter()
        .filter(|l| l.source == LoanSource::Temporary)
        .filter_map(|l| l.lender_place.as_ref().map(|p| (p.clone(), place_wording::PlacePhrase::code(l.lender.clone()))))
        .chain(facts.bindings.locals.iter().map(|(&l, n)| (PlaceId::local(l), place_wording::PlacePhrase::code(n.clone()))))
        .chain(facts.loans.iter().flat_map(|l| l.place_phrases.iter().map(|(p, w)| (p.clone(), w.clone()))))
        .chain(facts.columns.iter().map(|c| (c.place.clone(), place_wording::PlacePhrase::code(c.name.clone()))))
        .collect();
    let mut add_place_word = |p: &PlaceId| {
        if place_phrases.contains_key(p) { return; }
        let Some(root_name) = facts.bindings.locals.get(&p.local) else { return };
        if let Some(mir) = mir_place(tcx, body, p) {
            let local_name = |l: Local| facts.bindings.locals.get(&l).cloned();
            let spelled = place_wording::spell_phrase(tcx, Root::code(root_name.clone()), body.local_decls[p.local].ty, mir.projection, Style::Code(&local_name))
                .or_else(|| place_wording::spell_phrase(tcx, Root::code(root_name.clone()), body.local_decls[p.local].ty, mir.projection, Style::Words));
            if let Some(phrase) = spelled {
                place_phrases.insert(p.clone(), phrase);
            }
        }
    };
    let mut visit_endpoint = |ep: &Endpoint| match ep {
        Endpoint::Place(p) | Endpoint::Temporary(p) => add_place_word(p),
        Endpoint::Holders(ps) => for p in ps { add_place_word(p); },
        _ => {}
    };
    for a in arrows.iter().chain(arrow_records.iter().map(|r| &r.arrow)).chain(release_notes.iter().map(|n| &n.arrow)) {
        match a {
            Arrow::Move { from, to, .. } | Arrow::Copy { from, to, .. } => { visit_endpoint(from); visit_endpoint(to); }
            Arrow::Borrow { lender, holder, .. } => { visit_endpoint(lender); visit_endpoint(holder); }
            Arrow::Release { holder, lender, .. } => {
                if let Some(h) = holder { visit_endpoint(h); }
                if let Some(Lender::Column(e) | Lender::Deref(e)) = lender { visit_endpoint(e); }
            }
            Arrow::Return { from, .. } => visit_endpoint(from),
        }
    }
    for end in &end_occurrences {
        if let Some(Lender::Column(e) | Lender::Deref(e)) = &end.lender { visit_endpoint(e); }
    }
    for site in &arena.places {
        for p in &site.typed { add_place_word(p); }
    }
    let place_words: BTreeMap<PlaceId, String> = place_phrases.iter().map(|(p, ph)| (p.clone(), ph.to_plain())).collect();
    let static_words: std::collections::HashMap<rustc_hir::def_id::DefId, String> = statics.values()
        .map(|&def| (def, tcx.def_path_str(def))).collect();
    BodyModel {
        committed_arms: routes.committed_arms,
        body_id: BodyId::new(facts.def_id, facts.func.clone()),
        arrival_cfgs: facts.cfgs.clone(),
        nll_rows: facts.nll_rows.clone(),
        endpoint_columns: endpoint_columns(tcx, body, facts, binding_cache),
        place_words,
        place_phrases,
        static_words,
        sites: arena, effect_ids, exit_points: exit_points.clone(),
        loop_iterators: facts.iterators.iter().map(|it| it.storage.index()).collect(),
        column_places: facts.columns.iter().map(|c| c.place.clone()).collect(),
        drop_notes: facts.bindings.locals.keys()
            .map(|&l| (l, crate::ty_notes::drop_note(tcx, rustc_middle::ty::TypingEnv::post_analysis(tcx, body.source.def_id()), body.local_decls[l].ty)))
            .filter(|(_, note)| !note.is_empty())
            .collect(),
        drop_records, calls, macro_sites: macro_site_at.clone(), rc_calls, written_calls, chained_methods, result_types, pass_locals: routes.pass_locals.clone(), pass_locals_partial: routes.pass_locals_partial.clone(), pass_deads: routes.pass_deads.clone(), function: tcx.def_path_str(function.body),
        first_line: rows.clone().min().unwrap_or(function.line).min(function.line),
        last_line: rows.max().unwrap_or(function.line),
        ends: end_occurrences, places, places_by_local, arrows, arrow_records, arrow_instances, record_exec, record_apart, release_notes, coverage, fn_line: function.line, effects, branch_rows, arm_rows: routes.arm_rows.clone(), arm_tests: routes.arm_tests.clone(), test_sides: routes.test_sides.clone(),
        return_is_unit, return_is_copy, return_is_ref: ret_ty.is_ref(), return_type: crate::facts::semantics::ValueType::of(tcx, typing_env, body.return_ty()), return_paths, params, writes, owner_writes, payload_borrows, temporaries, synthetic_types, identity,
        loop_exit_arms: continuations.iter().filter(|a| loop_branches.contains(&a.branch)).map(|a| (branch_key(a.branch), a.index)).collect(),
        while_tests: routes.while_tests.clone(),
        transfers, branch_result_transfers, constructions, transfer_exemptions, transfer_inventory, reborrow_kills, param_arrivals, unused_args: transfer_census::unused_args(body), union_reads: transfer_census::union_reads(tcx, body), union_writes: transfer_census::union_writes(tcx, body),
        running: runs.iter().copied().filter(|b| !body[*b].is_cleanup).collect(),
        payload_holders: facts.payload_holders.clone(),
        shared_vectors: body.local_decls.iter_enumerated().filter_map(|(local, decl)| {
            let rustc_middle::ty::Adt(adt, args) = decl.ty.kind() else { return None };
            (tcx.is_diagnostic_item(rustc_span::sym::Vec, adt.did())
                && args.type_at(0).ref_mutability() == Some(rustc_middle::mir::Mutability::Not)).then_some(local)
        }).collect(),
        shared_tuple_vectors: body.local_decls.iter_enumerated().filter_map(|(local, decl)| {
            let rustc_middle::ty::Adt(adt, args) = decl.ty.kind() else { return None };
            if !tcx.is_diagnostic_item(rustc_span::sym::Vec, adt.did()) { return None; }
            let rustc_middle::ty::Tuple(items) = args.type_at(0).kind() else { return None };
            (!items.is_empty() && items.iter().all(|t| t.ref_mutability() == Some(rustc_middle::mir::Mutability::Not))).then_some(local)
        }).collect(),
        mixed_pairs: body.local_decls.iter_enumerated().filter_map(|(local, decl)| {
            use rustc_middle::mir::Mutability::{Mut, Not};
            let rustc_middle::ty::Adt(adt, args) = decl.ty.kind() else { return None };
            if !tcx.is_diagnostic_item(rustc_span::sym::Vec, adt.did()) { return None; }
            let rustc_middle::ty::Tuple(pair) = args.type_at(0).kind() else { return None };
            if pair.len() != 2 { return None; }
            match (pair[0].ref_mutability()?, pair[1].ref_mutability()?) {
                (Not, Mut) => Some((local, 0)),
                (Mut, Not) => Some((local, 1)),
                _ => None,
            }
        }).collect(),
        mentions: body.basic_blocks.iter_enumerated().flat_map(|(block, data)| {
            data.statements.iter().enumerate().filter_map(move |(statement_index, stmt)| {
                let StatementKind::PlaceMention(place) = &stmt.kind else { return None };
                Some((Location { block, statement_index }, place.as_local()?))
            })
        }).collect(),
        stored_in_receiver: facts.call_relationships.calls.iter().filter_map(|call| {
                let TerminatorKind::Call { func, fn_span, .. } = &body[call.location.block].terminator().kind else { return None };
                let callee = callee_name(tcx, func, *fn_span)?;
                Some((call.location, callee.rsplit("::").next().unwrap_or(&callee).to_owned(), call.holders.as_ref()?.receiver.as_ref()?))
            })
            .flat_map(|(at, callee, receiver)| receiver.loans.iter().filter(|operand| operand.signature_tied && receiver.stored_arguments.contains(&operand.argument))
                .map(move |operand| {
                    let loan = facts.loans.iter().find(|l| l.loan == operand.loan);
                    let issue = loan.and_then(|l| l.issue);
                    let shared_downgrade = operand.operand == crate::facts::StoredOperand::SharedReference
                        && loan.is_some_and(|l| l.kind == crate::facts::FactBorrowKind::Mut);
                    (operand.loan, ReceiverStore {
                        at, callee: callee.clone(), place: receiver.place.id(), receiver: receiver.place.name.clone(),
                        exact: receiver.stored_exact.contains(&operand.argument),
                        straight: straight_to_store(body, issue, at),
                        shared_downgrade,
                    })
                }))
            .fold(BTreeMap::new(), |mut acc: BTreeMap<usize, Vec<ReceiverStore>>, (loan, store)| {
                let stores = acc.entry(loan).or_default();
                if !stores.contains(&store) { stores.push(store); }
                acc
            }),
        stored_through,
        tied_only,
        places_by_locals, loop_heads,
        loop_ends: routes.loops.iter().filter(|lp| lp.ends).map(|lp| lp.end).collect(),
        loop_rows: routes.loops.iter().flat_map(|lp| [lp.head, lp.end]).collect(),
        iterator_ready: facts.iterators.iter().flat_map(|it| {
            // The desugaring's call site covers the whole loop.
            // IntoIterator's MIR span is just the iterable expression.
            let span = it.site;
            let start = tcx.row_of(span).0;
            let end = tcx.end_row_of(span).0;
            it.bindings.iter().filter(move |_| start < end).map(move |b| (b.local, end))
        }).collect(),
        binding_rows: let_bindings.completions.iter().map(|(&l, c)| (l, c.row)).collect(),
        let_patterns: let_bindings.patterns, same_names: same_name_bindings(tcx, body, facts),
        branch_forks: facts.switches.iter().filter_map(|sw| Some((branch_key(sw.branch?), sw.edge.switch)))
            .fold(BTreeMap::new(), |mut acc, (k, loc)| {
                acc.entry(k).and_modify(|cur| {
                    if exec_order.before(loc, *cur) { *cur = loc; }
                }).or_insert(loc);
                acc
            }),
        branch_joins: fork_rows.iter().filter_map(|(b, _)| Some((branch_key(*b), facts.legs.join(*b)?))).collect(),
        exec_order,
    }
}

fn unwrap_reference<'tcx>(tcx: TyCtxt<'tcx>, body: &Body<'tcx>, at: Location) -> bool {
    let TerminatorKind::Call { func, destination, target: Some(_), .. } = &body[at.block].terminator().kind else { return false };
    func.const_fn_def().is_some_and(|(id, _)| tcx.is_diagnostic_item(rustc_span::Symbol::intern("option_unwrap"), id))
        && destination.ty(body, tcx).ty.is_ref()
}
