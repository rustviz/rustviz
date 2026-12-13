//! Stage 1 of `body_facts`: variable metadata, runtime/drop/wording MIR bodies,
//! shared `BodyEnv` + `FlowCursors`, call/lender flags, and column + short-circuit maps.

use super::*;

/// Owned MIR clones and CFG reachability sets built from the borrowck body.
/// Stored on the stack in `body_facts` so `BodyEnv` and `FlowCursors` can borrow them.
pub(super) struct RuntimeBodies<'tcx> {
    pub(super) rt_body: Body<'tcx>,
    pub(super) drop_body: Body<'tcx>,
    pub(super) wording_body_owned: Body<'tcx>,
    pub(super) runs: BTreeSet<BasicBlock>,
    pub(super) checked: BTreeSet<BasicBlock>,
    pub(super) runtime_copies: BTreeMap<BasicBlock, Vec<BasicBlock>>,
    pub(super) executes: BTreeSet<BasicBlock>,
    pub(super) original_blocks: BTreeMap<BasicBlock, BasicBlock>,
    pub(super) repeated_arguments: bool,
    pub(super) repeated_comparisons: bool,
}

/// Shared immutable inputs and dataflow entry maps for `body_facts` stages.
pub(super) struct BodyEnv<'a, 'bwf, 'tcx> {
    pub(super) tcx: TyCtxt<'tcx>,
    pub(super) bwf: &'bwf BodyWithBorrowckFacts<'tcx>,
    pub(super) body: &'bwf Body<'tcx>,
    pub(super) def_id: rustc_hir::def_id::DefId,
    pub(super) typing_env: TypingEnv<'tcx>,
    pub(super) cx: &'a Cx<'bwf, 'tcx>,
    pub(super) bindings: &'a crate::expr_visitor_utils::BindingNameCache,
    pub(super) switches: &'a [SwitchExit],
    pub(super) constant_refs: &'a BTreeSet<Local>,
    pub(super) skipped_closure_returns: &'a BTreeMap<BasicBlock, Option<Location>>,
    pub(super) rt_body: &'a Body<'tcx>,
    pub(super) drop_body: &'a Body<'tcx>,
    pub(super) wording_body: &'a Body<'tcx>,
    pub(super) runs: &'a BTreeSet<BasicBlock>,
    pub(super) checked: &'a BTreeSet<BasicBlock>,
    pub(super) runtime_copies: &'a BTreeMap<BasicBlock, Vec<BasicBlock>>,
    pub(super) executes: &'a BTreeSet<BasicBlock>,
    pub(super) original_blocks: &'a BTreeMap<BasicBlock, BasicBlock>,
    pub(super) move_data: &'a MoveData<'tcx>,
    pub(super) drop_md: &'a MoveData<'tcx>,
    pub(super) rt_md: &'a MoveData<'tcx>,
    pub(super) moved_entry: &'a BTreeMap<BasicBlock, BTreeSet<MovePathIndex>>,
    pub(super) unassigned_entry: &'a BTreeMap<BasicBlock, BTreeSet<MovePathIndex>>,
    pub(super) rt_moved_entry: &'a BTreeMap<BasicBlock, BTreeSet<MovePathIndex>>,
    pub(super) rt_must_moved_entry: &'a BTreeMap<BasicBlock, BTreeSet<MovePathIndex>>,
    pub(super) rt_unassigned_entry: &'a BTreeMap<BasicBlock, BTreeSet<MovePathIndex>>,
    pub(super) wording_moves: &'a Option<BTreeMap<BasicBlock, BTreeSet<MovePathIndex>>>,
}

/// Mutable MIR dataflow cursors shared across `body_facts` stages.
pub(super) struct FlowCursors<'a, 'bwf, 'tcx> {
    pub(super) flow: Flow<'a, 'bwf, 'tcx>,
    pub(super) drop_init: ResultsCursor<'a, 'tcx, MaybeInitializedPlaces<'a, 'tcx>>,
    pub(super) drop_uninit: ResultsCursor<'a, 'tcx, MaybeUninitializedPlaces<'a, 'tcx>>,
    pub(super) wording_init: Option<ResultsCursor<'a, 'tcx, MaybeInitializedPlaces<'a, 'tcx>>>,
    pub(super) scope_wording: Option<Flow<'a, 'a, 'tcx>>,
    pub(super) rt: Flow<'a, 'a, 'tcx>,
    pub(super) storage: ResultsCursor<'bwf, 'tcx, MaybeStorageLive<'static>>,
    pub(super) inscope: ResultsCursor<'bwf, 'tcx, Borrows<'bwf, 'tcx>>,
}

/// Call-outlives and lender-reassignment flags plus exclusive switch edges.
pub(super) struct CallAndLenderFlags {
    pub(super) exclusive_edges: Vec<(SwitchEdge, BTreeSet<BasicBlock>)>,
    pub(super) outlives_call_loans: BTreeSet<usize>,
    pub(super) lender_reassigned_while_live: BTreeSet<usize>,
}

/// Column inventory, synthetic field columns, and short-circuit branches.
pub(super) struct ColumnsData<'tcx> {
    pub(super) columns: Vec<(MovePathIndex, Place<'tcx>, String)>,
    pub(super) column_info: Vec<ColumnInfo>,
    pub(super) private_scope_fields: Vec<(MovePathIndex, Place<'tcx>, String)>,
    pub(super) synth: Vec<(MovePathIndex, Place<'tcx>, String)>,
    pub(super) short_circuit_branches: rustc_data_structures::fx::FxHashSet<rustc_hir::HirId>,
}

impl<'a, 'bwf, 'tcx> BodyEnv<'a, 'bwf, 'tcx> {
    /// Erases regions and computes `(is_copy, needs_drop, erased_ty)`.
    pub(super) fn ty_info(&self, ty: Ty<'tcx>) -> (bool, bool, Ty<'tcx>) {
        let ty = self.tcx.erase_and_anonymize_regions(ty);
        (self.tcx.type_is_copy_modulo_regions(self.typing_env, ty), ty.needs_drop(self.tcx, self.typing_env), ty)
    }

    /// Returns the inner region if `ty` is `Option<&'r T>` / `Option<&'r mut T>`.
    pub(super) fn option_ref_region(&self, ty: Ty<'tcx>) -> Option<rustc_middle::ty::Region<'tcx>> {
        let TyKind::Adt(def, args) = ty.kind() else { return None };
        if !self.tcx.is_diagnostic_item(rustc_span::sym::Option, def.did()) { return None; }
        let TyKind::Ref(region, ..) = args.type_at(0).kind() else { return None };
        Some(*region)
    }

    /// Yields every reachable runtime copy of `bb` (including `bb` itself if reachable).
    pub(super) fn runtime_blocks(&self, bb: BasicBlock) -> impl Iterator<Item = BasicBlock> + '_ {
        std::iter::once(bb)
            .chain(self.runtime_copies.get(&bb).into_iter().flatten().copied())
            .filter(|b| self.executes.contains(b))
    }

    /// Yields every reachable runtime copy of `loc`.
    pub(super) fn runtime_locations(&self, loc: Location) -> impl Iterator<Item = Location> + '_ {
        self.runtime_blocks(loc.block).map(move |block| Location { block, ..loc })
    }

    /// Returns all reachable runtime copies of `loc` collected into a `Vec`.
    pub(super) fn runtime_sites(&self, loc: Location) -> Vec<Location> {
        self.runtime_locations(loc).collect()
    }

    /// Whether any runtime copy of `block` executes.
    pub(super) fn executes_at(&self, block: BasicBlock) -> bool {
        self.runtime_blocks(block).next().is_some()
    }

    /// Maps a cloned runtime location back to its original borrowck MIR location.
    pub(super) fn original_location(&self, loc: Location) -> Location {
        Location {
            block: self.original_blocks.get(&loc.block).copied().unwrap_or(loc.block),
            ..loc
        }
    }

    /// Row helper over `rt_body`.
    pub(super) fn runtime_rows(&self) -> Rows<'a, 'tcx> {
        Rows { body: self.rt_body, tcx: self.tcx }
    }

    /// Original MIR successors executed from any runtime copy of `loc`.
    pub(super) fn executed_successors(&self, loc: Location) -> BTreeSet<Location> {
        let runtime_rows = self.runtime_rows();
        self.runtime_locations(loc)
            .flat_map(|at| runtime_rows.real_succs(at))
            .filter(|s| self.executes.contains(&s.block))
            .map(|s| self.original_location(s))
            .collect()
    }

    /// Enclosing exclusive switch edges that dominate every executable copy of `at`.
    pub(super) fn issuance_path(&self, exclusive_edges: &[(SwitchEdge, BTreeSet<BasicBlock>)], at: Location) -> Vec<SwitchEdge> {
        let dom = self.rt_body.basic_blocks.dominators();
        let blocks: Vec<_> = self.runtime_blocks(at.block).collect();
        exclusive_edges.iter().filter_map(|(edge, targets)| {
            (!blocks.is_empty() && blocks.iter().all(|&block| targets.iter().any(|&target| dom.dominates(target, block))))
                .then_some(*edge)
        }).collect()
    }

    /// Fixed-length array length for `place`, if `place` has type `[T; N]`.
    pub(super) fn array_len(&self, place: Place<'tcx>) -> Option<usize> {
        match place.ty(&self.body.local_decls, self.tcx).ty.kind() {
            TyKind::Array(_, len) => len.try_to_target_usize(self.tcx).and_then(|n| usize::try_from(n).ok()),
            _ => None,
        }
    }

    /// Display label for a `PlaceId` resolved back into MIR.
    pub(super) fn holder_label(&self, place: &PlaceId) -> Option<String> {
        crate::facts::draw_model::mir_place(self.tcx, self.body, place).and_then(|p| self.cx.name(p))
    }

    /// Whether a `Drop` of `place` at `target` is a reassignment replacement drop.
    pub(super) fn drops_at_reassign(&self, place: Place<'tcx>, target: BasicBlock) -> bool {
        replacement_store(self.body, place, target).is_some()
    }

    /// Whether location `a` dominates location `b` in `body`.
    pub(super) fn ldom(&self, a: Location, b: Location) -> bool {
        if a.block == b.block { a.statement_index <= b.statement_index } else { self.body.basic_blocks.dominators().dominates(a.block, b.block) }
    }

    /// Classifies whether a destructor at `loc` is reached only through early `exits`,
    /// shared with normal execution, or normal only.
    pub(super) fn drop_route(&self, loc: Location, exits: &[(usize, Location)]) -> DropRoute {
        if exits.is_empty() { return DropRoute::Normal; }
        let real_predecessors = self.drop_body.basic_blocks.predecessors();
        let mut seen: BTreeSet<_> = exits.iter().map(|(_, at)| *at).collect();
        let mut work = vec![loc];
        while let Some(at) = work.pop() {
            if !seen.insert(at) { continue; }
            if at == Location::START { return DropRoute::Shared; }
            if at.statement_index > 0 {
                work.push(Location { statement_index: at.statement_index - 1, ..at });
            } else {
                work.extend(real_predecessors[at.block].iter()
                    .filter(|p| self.runs.contains(p) && !self.body.basic_blocks[**p].is_cleanup)
                    .map(|p| self.body.terminator_loc(*p)));
            }
        }
        DropRoute::ExitOnly
    }

    /// Locates the residual conversion call for a `?` desugaring at `at`.
    pub(super) fn residual_site(&self, at: Location) -> Option<(Location, Span)> {
        let span = self.body.source_info(at).span;
        if !span.is_desugaring(rustc_span::DesugaringKind::QuestionMark) { return None; }
        let is_conversion = |loc: Location| loc == self.body.terminator_loc(loc.block)
            && matches!(&self.body[loc.block].terminator().kind, TerminatorKind::Call { func, .. }
                if is_residual_conversion(self.tcx, func));
        let call = if is_conversion(at) { at } else {
            preceding_call(self.body, at, |f| is_residual_conversion(self.tcx, f))?
        };
        Some((call, self.body.source_info(call).span.with_parent(None)))
    }

    /// Source callsite span of a `?` residual conversion at `at`.
    pub(super) fn try_span(&self, at: Location) -> Option<Span> {
        self.residual_site(at).map(|(_, site)| site.source_callsite())
    }

    /// Whether a residual conversion call executes (not skipped after a non-returning closure).
    pub(super) fn residual_runs(&self, call: Location) -> bool {
        self.executes_at(call.block) && !self.skipped_closure_returns.contains_key(&call.block)
    }

    /// Exit span for a scope end at `at`, preferring `?` callsite span when applicable.
    pub(super) fn scope_site(&self, at: Location) -> Span {
        self.try_span(at).unwrap_or_else(|| self.cx.r.exit_span(at))
    }

    /// Whether a backward CFG walk may step through `loc`.
    pub(super) fn can_walk_back(&self, loc: Location, imaginary: bool) -> bool {
        !self.body.basic_blocks[loc.block].is_cleanup && (imaginary || self.runs.contains(&loc.block))
    }

    /// Real predecessors for executable blocks, borrowck predecessors for imaginary blocks.
    pub(super) fn predecessors(&self, loc: Location) -> &[BasicBlock] {
        if self.runs.contains(&loc.block) {
            &self.drop_body.basic_blocks.predecessors()[loc.block]
        } else {
            &self.body.basic_blocks.predecessors()[loc.block]
        }
    }
}

impl<'tcx> ColumnsData<'tcx> {
    /// Looks up the display name for a real column move path.
    pub(super) fn column_name(&self, mpi: MovePathIndex) -> Option<String> {
        self.columns.iter().find(|(m, _, _)| *m == mpi).map(|(_, _, n)| n.clone())
    }
}

/// Stage 1a: collects `VarInfo` metadata for every user local and closure-capture alias
/// from `cx.names` and the MIR local declarations.
pub(super) fn collect_variables<'tcx>(
    tcx: TyCtxt<'tcx>,
    body: &Body<'tcx>,
    typing_env: TypingEnv<'tcx>,
    cx: &Cx<'_, 'tcx>,
) -> Vec<VarInfo> {
    // ---- variables ---------------------------------------------------------
    let ty_info = |ty: rustc_middle::ty::Ty<'tcx>| {
        let ty = tcx.erase_and_anonymize_regions(ty);
        (tcx.type_is_copy_modulo_regions(typing_env, ty), ty.needs_drop(tcx, typing_env), ty)
    };
    let kind_of = |ty: rustc_middle::ty::Ty<'tcx>| match ty.kind() {
        TyKind::Ref(_, _, rustc_middle::mir::Mutability::Mut) => VarKind::MutRef,
        TyKind::Ref(..) => VarKind::SharedRef,
        _ => VarKind::Owner,
    };
    let option_ref_region = |ty: rustc_middle::ty::Ty<'tcx>| {
        let TyKind::Adt(def, args) = ty.kind() else { return None };
        if !tcx.is_diagnostic_item(rustc_span::sym::Option, def.did()) { return None; }
        let TyKind::Ref(region, ..) = args.type_at(0).kind() else { return None };
        Some(*region)
    };
    let mut vars: Vec<VarInfo> = Vec::new();
    for (local, name) in &cx.names.locals {
        let decl = &body.local_decls[*local];
        let (copy, needs_drop, ty) = ty_info(decl.ty);
        vars.push(VarInfo {
            name: name.clone(),
            local: local.index(),
            decl_line: cx.r.line_lo(decl.source_info.span),
            kind: kind_of(ty),
            copy,
            needs_drop,
            ty: crate::expr_visitor_utils::without_closure_paths(tcx, ty, ty.to_string()),
            capture: None,
        });
    }
    for (place, name, cap) in &cx.names.aliases {
        let pty = place.ty(&body.local_decls, tcx).ty;
        let (copy, needs_drop, ty) = ty_info(pty);
        vars.push(VarInfo {
            name: name.clone(),
            local: place.local.index(),
            decl_line: cx.r.line_lo(body.span),
            kind: kind_of(ty),
            copy,
            needs_drop,
            ty: crate::expr_visitor_utils::without_closure_paths(tcx, ty, ty.to_string()),
            capture: Some(match cap {
                Capture::ByValue => CaptureKind::ByValue,
                Capture::ByRef => CaptureKind::ByRef,
                Capture::ByMutRef => CaptureKind::ByMutRef,
                Capture::ByUniqueRef => CaptureKind::ByUniqueRef,
            }),
        });
    }

    let _ = option_ref_region;
    vars
}

/// Stage 1b: clones the borrowck MIR into `drop_body`, `rt_body` (with false edges and
/// constant switches pruned plus nonempty range copies), and `wording_body`, along with
/// reachability sets (`runs`, `checked`, `executes`) and `original_blocks`.
pub(super) fn build_runtime_bodies<'tcx>(
    tcx: TyCtxt<'tcx>,
    body: &Body<'tcx>,
    typing_env: TypingEnv<'tcx>,
) -> RuntimeBodies<'tcx> {
    // What runs: drop elaboration works on the CFG without borrowck's
    // imaginary edges (`FalseEdge`'s `else` of an irrefutable `if let`), so
    // a drop's kind (definite / flag) is read there.
    let mut rt_body = body.clone();
    for data in rt_body.basic_blocks_mut().iter_mut() {
        let t = data.terminator_mut();
        if let TerminatorKind::FalseEdge { real_target, .. } | TerminatorKind::FalseUnwind { real_target, .. } = t.kind {
            t.kind = TerminatorKind::Goto { target: real_target };
        }
    }
    // Blocks that run: borrowck checks the imaginary ones too (states keep
    // its view), but events only happen on code that runs.
    let mut runs: BTreeSet<rustc_middle::mir::BasicBlock> = BTreeSet::new();
    {
        let mut work = vec![rustc_middle::mir::START_BLOCK];
        while let Some(bb) = work.pop() {
            // (MIR's `unreachable` fall-throughs don't run either.)
            if !is_unreachable(&rt_body, bb) && runs.insert(bb) {
                work.extend(rt_body.basic_blocks[bb].terminator().successors());
            }
        }
    }
    let mut checked = BTreeSet::new();
    {
        let mut work = vec![rustc_middle::mir::START_BLOCK];
        while let Some(bb) = work.pop() {
            if !is_unreachable(body, bb) && !body[bb].is_cleanup && checked.insert(bb) {
                work.extend(body[bb].terminator().successors());
            }
        }
    }
    // Drop elaboration runs before the constant and range refinements.
    // Record a runtime flag even if the executable paths all set it.
    let drop_body = rt_body.clone();
    // Keep the checked CFG for usability and for describing the effects
    // in source arms. Runtime initialization also excludes a switch edge
    // when MIR supplies a constant condition.
    for data in rt_body.basic_blocks_mut().iter_mut() {
        let TerminatorKind::SwitchInt { discr, targets } = &data.terminator().kind else { continue };
        let constant = match discr {
            Operand::Constant(c) => Some(c),
            Operand::Copy(place) | Operand::Move(place) => data.statements.last().and_then(|s| {
                let StatementKind::Assign(a) = &s.kind else { return None };
                let Rvalue::Use(Operand::Constant(c)) = &a.1 else { return None };
                (place == &a.0 && place.as_local().is_some()).then_some(c)
            }),
            _ => None,
        };
        if let Some(value) = constant.filter(|c| c.const_.ty().is_bool())
            .and_then(|c| c.const_.try_eval_bool(tcx, typing_env)) {
            data.terminator_mut().kind = TerminatorKind::Goto { target: targets.target_for_value(u128::from(value)) };
        }
    }
    let runtime_copies = crate::facts::runtime::enter_nonempty_ranges(tcx, typing_env, &mut rt_body);
    let mut executes = BTreeSet::new();
    let mut work = vec![rustc_middle::mir::START_BLOCK];
    while let Some(bb) = work.pop() {
        if (bb.index() >= body.basic_blocks.len() || runs.contains(&bb)) && executes.insert(bb) {
            work.extend(rt_body.basic_blocks[bb].terminator().successors());
        }
    }
    let original_blocks: BTreeMap<_, _> = runtime_copies.iter()
        .flat_map(|(&original, copies)| copies.iter().map(move |&copy| (copy, original))).collect();
    // Keep the row and loan model's executable edges. Repeated Boolean
    // tests refine only the move and next-write explanations.
    let mut wording_body = rt_body.clone();
    let repeated_arguments = simplify_repeated_argument_tests(&mut wording_body);
    let repeated_comparisons = simplify_adjacent_comparisons(&mut wording_body);

    RuntimeBodies {
        rt_body,
        drop_body,
        wording_body_owned: wording_body,
        runs,
        checked,
        runtime_copies,
        executes,
        original_blocks,
        repeated_arguments,
        repeated_comparisons,
    }
}

/// Stage 1c: computes exclusive switch edges on `rt_body`, loans whose region outlives
/// a call, and loans whose lender is reassigned while the loan is in scope.
#[allow(clippy::too_many_arguments)]
pub(super) fn collect_call_and_lender_flags<'bwf, 'tcx>(
    tcx: TyCtxt<'tcx>,
    bwf: &'bwf BodyWithBorrowckFacts<'tcx>,
    body: &'bwf Body<'tcx>,
    rb: &RuntimeBodies<'tcx>,
    switches: &[SwitchExit],
    inscope: &mut ResultsCursor<'bwf, 'tcx, Borrows<'bwf, 'tcx>>,
) -> CallAndLenderFlags {
    let rt_body = &rb.rt_body;
    let executes = &rb.executes;
    let runs = &rb.runs;
    let runtime_copies = &rb.runtime_copies;
    let original_blocks = &rb.original_blocks;
    let runtime_blocks = |bb| std::iter::once(bb)
        .chain(runtime_copies.get(&bb).into_iter().flatten().copied())
        .filter(|b| executes.contains(b));
    let runtime_locations = |loc: Location| runtime_blocks(loc.block)
        .map(move |block| Location { block, ..loc });
    let original_location = |loc: Location| Location {
        block: original_blocks.get(&loc.block).copied().unwrap_or(loc.block),
        ..loc
    };
    let runtime_rows = Rows { body: rt_body, tcx };
    // A target block can also be reached through another arm. Require
    // this edge to dominate the target before using block dominance to
    // establish which enclosing decisions an issuance depends on.
    let dom = rt_body.basic_blocks.dominators();
    let exclusive_edges: Vec<_> = switches.iter().filter_map(|s| {
        let edge = s.edge;
        let targets: BTreeSet<_> = runtime_locations(edge.switch).flat_map(|at| runtime_rows.real_succs(at))
            .filter(|target| executes.contains(&target.block) && original_location(*target).block == edge.successor)
            .map(|target| target.block).filter(|&target| {
                let mut enters_from_switch = false;
                let exclusive = rt_body.basic_blocks.predecessors()[target].iter().copied()
                    .filter(|p| executes.contains(p)).all(|p| {
                        if dom.dominates(target, p) { return true; }
                        let from_switch = original_location(rt_body.terminator_loc(p)) == edge.switch;
                        enters_from_switch |= from_switch;
                        from_switch
                    });
                exclusive && enters_from_switch
            }).collect();
        (!targets.is_empty()).then_some((edge, targets))
    }).collect();

    let mut outlives_call_loans = BTreeSet::new();
    for (bb, data) in body.basic_blocks.iter_enumerated() {
        let term = data.terminator();
        let TerminatorKind::Call { args, target: Some(target), .. } = &term.kind else { continue };
        let call_loc = body.terminator_loc(bb);
        inscope.seek_before_primary_effect(Location { block: *target, statement_index: 0 });
        for arg in args {
            if arg.node.ty(&body.local_decls, tcx).ref_mutability() != Some(rustc_hir::Mutability::Mut) { continue; }
            let issue = arg.node.place().and_then(|p| crate::facts::call_wording::operand_borrow(body, call_loc, p));
            let loan_idx = issue.and_then(|(loc, _)| bwf.borrow_set.location_map().get_index_of(&loc));
            if let Some(idx) = loan_idx.filter(|&idx| inscope.get().contains(BorrowIndex::from_usize(idx))) {
                outlives_call_loans.insert(idx);
            }
        }
    }
    let mut lender_reassigned_while_live = BTreeSet::new();
    for (bb, data) in body.basic_blocks.iter_enumerated() {
        if !runs.contains(&bb) { continue; }
        for (si, stmt) in data.statements.iter().enumerate() {
            let StatementKind::Assign(assign) = &stmt.kind else { continue };
            let place = &assign.0;
            // (txfix25 C058: also a reference stored in a field, `h.r = &mut
            // f` while a reborrow of `*h.r` is live: the assigned place is
            // the one the loan dereferences.)
            let n = place.projection.len();
            if n > 0 && !place.projection.iter().all(|p| matches!(p, rustc_middle::mir::ProjectionElem::Field(..))) { continue; }
            inscope.seek_before_primary_effect(Location { block: bb, statement_index: si });
            for idx in inscope.get().iter() {
                let bp = bwf.borrow_set[idx].borrowed_place();
                let through = bp.local == place.local && if n == 0 { bp.is_indirect() } else {
                    // (Field by index: their types carry different regions.)
                    bp.projection.len() > n && bp.projection[..n].iter().zip(place.projection.iter()).all(|(a, b)| matches!((a, b),
                        (rustc_middle::mir::ProjectionElem::Field(i, _), rustc_middle::mir::ProjectionElem::Field(j, _)) if *i == j))
                        && matches!(bp.projection[n], rustc_middle::mir::ProjectionElem::Deref)
                };
                if through {
                    lender_reassigned_while_live.insert(idx.as_usize());
                }
            }
        }
        if let TerminatorKind::Call { destination, .. } = &data.terminator().kind {
            if destination.projection.is_empty() {
                inscope.seek_before_primary_effect(body.terminator_loc(bb));
                for idx in inscope.get().iter() {
                    let bp = bwf.borrow_set[idx].borrowed_place();
                    if bp.local == destination.local && bp.is_indirect() {
                        lender_reassigned_while_live.insert(idx.as_usize());
                    }
                }
            }
        }
    }

    CallAndLenderFlags {
        exclusive_edges,
        outlives_call_loans,
        lender_reassigned_while_live,
    }
}

/// Stage 1d: gathers real and synthetic column move paths (`columns`, `synth`, `column_info`,
/// `private_scope_fields`) and records drawn short-circuit conditional branches (extending `switches`).
#[allow(clippy::too_many_arguments)]
pub(super) fn collect_columns_and_short_circuits<'tcx>(
    tcx: TyCtxt<'tcx>,
    body: &Body<'tcx>,
    def_id: rustc_hir::def_id::DefId,
    typing_env: TypingEnv<'tcx>,
    cx: &Cx<'_, 'tcx>,
    move_data: &MoveData<'tcx>,
    runs: &BTreeSet<BasicBlock>,
    switches: &mut Vec<SwitchExit>,
) -> ColumnsData<'tcx> {
    let ty_info = |ty: Ty<'tcx>| {
        let ty = tcx.erase_and_anonymize_regions(ty);
        (tcx.type_is_copy_modulo_regions(typing_env, ty), ty.needs_drop(tcx, typing_env), ty)
    };
    let array_len = |place: Place<'tcx>| match place.ty(&body.local_decls, tcx).ty.kind() {
        TyKind::Array(_, len) => len.try_to_target_usize(tcx).and_then(|n| usize::try_from(n).ok()),
        _ => None,
    };
    // Columns: move paths of user variables, their fields and Box payloads.
    let mut columns: Vec<(MovePathIndex, Place<'tcx>, String)> = Vec::new();
    let mut column_info: Vec<ColumnInfo> = Vec::new();
    for (mpi, mp) in move_data.move_paths.iter_enumerated() {
        let Some((root, skip, _)) = cx.names.root(mp.place) else { continue };
        if !column_projection(body, mp.place, skip) {
            continue;
        }
        let Some(n) = cx.name(mp.place) else { continue };
        let (copy, needs_drop, _) = ty_info(mp.place.ty(&body.local_decls, tcx).ty);
        let kind = if mp.place.projection.len() == skip {
            ColumnKind::Var
        } else if mp.place.projection.last() == Some(&ProjectionElem::Deref) {
            ColumnKind::BoxPayload
        } else {
            ColumnKind::Field
        };
        column_info.push(ColumnInfo { place: PlaceId::new(tcx, mp.place), local: mp.place.local, name: n.clone(), parent: None, root, kind, copy, needs_drop, value_type: crate::facts::semantics::ValueType::of(tcx, body.typing_env(tcx), mp.place.ty(body, tcx).ty), is_box: mp.place.ty(&body.local_decls, tcx).ty.is_box(), box_allocates: box_allocates(tcx, body.typing_env(tcx), mp.place.ty(&body.local_decls, tcx).ty), array_len: array_len(mp.place), hidden_fields: false });
        columns.push((mpi, mp.place, n));
    }
    // Fields with no move path of their own (nothing moves or assigns them
    // alone): rustc tracks them with the nearest ancestor that has one, so
    // their state follows it (`p.b` once `p.a` was moved is `own`; `h.r` is
    // moved with `h`). Every field the source can name gets a column: of a
    // tuple or a struct of this crate (any struct some of whose fields have
    // move paths), nested ones too, and the fields of a struct a reference
    // variable points to (`self.a` through `&mut self`: its loans restrict
    // `self.a` alone, its state is the reference's).
    let mut private_scope_fields = Vec::new();
    let mut synth: Vec<(MovePathIndex, Place<'tcx>, String)> = Vec::new();
    // Fields the source can't name from this body (private to another
    // module) get no column.
    let here = tcx.parent_module_from_def_id(def_id.expect_local()).to_def_id();
    let mut work: Vec<(MovePathIndex, Place<'tcx>, bool)> = columns.iter().map(|(m, p, _)| (*m, *p, true)).collect();
    while let Some((mpi, place, real)) = work.pop() {
        let mut kids: BTreeSet<usize> = BTreeSet::new();
        let mut payload = false;
        if real {
            let mut c = move_data.move_paths[mpi].first_child;
            while let Some(ch) = c {
                match move_data.move_paths[ch].place.projection.last() {
                    Some(ProjectionElem::Field(f, _)) => {
                        kids.insert(f.index());
                    }
                    Some(ProjectionElem::Deref) => payload = true,
                    _ => {}
                }
                c = move_data.move_paths[ch].next_sibling;
            }
        }
        let parent_place = PlaceId::new(tcx, place);
        let mut pty = place.ty(&body.local_decls, tcx).ty;
        let mut place = place;
        // Auto-deref, as the source's `x.f` does: through a reference
        // variable (`self.a` of `&mut self`, `r.f` of `&&S`) and through a
        // Box whose contents have no move path of their own (`b.s` of a
        // `Box<H>`; else `*b`'s own column gives them).
        if real && !payload {
            loop {
                let inner = match pty.kind() {
                    TyKind::Ref(_, inner, _) if place.projection.iter().all(|e| e == ProjectionElem::Deref) && cx.names.locals.contains_key(&place.local) => *inner,
                    _ if pty.is_box() => pty.boxed_ty().unwrap_or(pty),
                    _ => break,
                };
                if inner == pty {
                    break;
                }
                place = tcx.mk_place_deref(place);
                pty = inner;
            }
        }
        let nameable = match pty.kind() {
            TyKind::Adt(def, _) => def.is_struct() && (def.did().is_local() || !kids.is_empty()),
            TyKind::Tuple(_) => true,
            _ => false,
        };
        if !nameable {
            continue;
        }
        let fields: Vec<(rustc_middle::ty::Ty<'tcx>, bool)> = match pty.kind() {
            TyKind::Adt(def, args) => def
                .non_enum_variant()
                .fields
                .iter()
                .map(|fd| (fd.ty(tcx, args), tcx.visibility(fd.did).is_accessible_from(here, tcx)))
                .collect(),
            TyKind::Tuple(tys) => tys.iter().map(|t| (t, true)).collect(),
            _ => continue,
        };
        if fields.iter().enumerate().any(|(i, (_, visible))| !visible && !kids.contains(&i)) {
            if let Some(c) = column_info.iter_mut().find(|c| c.place == parent_place) {
                c.hidden_fields = true;
            }
        }
        for (i, (fty, visible)) in fields.into_iter().enumerate() {
            if kids.contains(&i) {
                continue;
            }
            let fp = tcx.mk_place_field(place, rustc_abi::FieldIdx::from_usize(i), fty);
            let Some(n) = cx.name(fp) else { continue };
            // A legacy field column may picture a private field. Describe
            // its scope from its typed projection without publishing a
            // name the source cannot access in the state table.
            if !visible {
                private_scope_fields.push((mpi, fp, n));
                continue;
            }
            let Some((root, _, _)) = cx.names.root(fp) else { continue };
            // (Two variables of one name in sibling scopes share a column
            // name; each keeps its own places, and its own record of the
            // part, as each keeps its own record of the variable: lfR, R9,
            // D29: the first `p`'s `p.name` got no init or drop mark.)
            if !column_info.iter().any(|c| c.place == PlaceId::new(tcx, fp)) {
                let (copy, needs_drop, _) = ty_info(fty);
                column_info.push(ColumnInfo { place: PlaceId::new(tcx, fp), local: fp.local, name: n.clone(), parent: None, root, kind: ColumnKind::Field, copy, needs_drop, value_type: crate::facts::semantics::ValueType::of(tcx, body.typing_env(tcx), fty), is_box: fty.is_box(), box_allocates: box_allocates(tcx, body.typing_env(tcx), fty), array_len: array_len(fp), hidden_fields: false });
            }
            synth.push((mpi, fp, n));
            // (Nested structs and tuples; never through a reference or a
            // Box stored in a field, so the type nesting bounds this.)
            work.push((mpi, fp, false));
        }
    }
    let displayed: std::collections::HashMap<_, _> = columns.iter().chain(&synth)
        .map(|(_, place, name)| ((place.local, &place.projection[..]), name.as_str())).collect();
    let parents: BTreeMap<_, _> = columns.iter().chain(&synth).filter_map(|(_, place, name)| {
        let parent = place.iter_projections().filter_map(|(prefix, _)| {
            displayed.get(&(prefix.local, prefix.projection))
                .copied().filter(|parent| *parent != name)
        }).last()?;
        Some(((place.local, name.as_str()), parent))
    }).collect();
    for column in &mut column_info {
        column.parent = parents.get(&(column.local, column.name.as_str())).map(|p| (*p).to_owned());
    }
    let column_name = |mpi: MovePathIndex| columns.iter().find(|(m, _, _)| *m == mpi).map(|(_, _, n)| n.clone());
    let body_root = tcx.hir_body_owned_by(def_id.expect_local()).value.hir_id;
    let mut short_circuit_branches = rustc_data_structures::fx::FxHashSet::default();
    for &block in runs {
        let data = &body[block];
        let call = body.terminator_loc(block);
        let TerminatorKind::Call { func, args, .. } = &data.terminator().kind else { continue };
        if data.is_cleanup || !func.const_fn_def().is_some_and(|(def, _)| tcx.is_diagnostic_item(rustc_span::sym::mem_drop, def)) {
            continue;
        }
        let [arg] = args.as_ref() else { continue };
        let Operand::Move(source) = arg.node else { continue };
        // The compiler's source scope identifies the operand that contains
        // the call. The places and their move sites come from the MIR CFG.
        let mut child = body.location_to_hir_id(call);
        let mut short_circuit = None;
        for (parent, node) in tcx.hir_parent_iter(child) {
            use rustc_hir::{BinOpKind, ExprKind, Node};
            if child == body_root { break; }
            if matches!(node, Node::Expr(e)
                if matches!(e.kind, ExprKind::Binary(op, _, rhs)
                    if matches!(op.node, BinOpKind::And | BinOpKind::Or) && rhs.hir_id == child))
            {
                short_circuit = Some(parent);
                break;
            }
            child = parent;
        }
        let Some(branch) = short_circuit else { continue };
        for (at, source) in cx.moved_argument_sources(call, source, &runs) {
            // Fields without their own move path are taken by the same
            // move, including reference fields of Copy type.
            if !move_data.loc_map[at].iter().any(|&m| move_data.move_paths[move_data.moves[m].path].place == source) {
                continue;
            }
            let has_ref_field = columns.iter().chain(&synth).any(|(_, place, _)| {
                place.local == source.local && place.projection.len() > source.projection.len()
                    && place.projection.starts_with(source.projection) && place.ty(&body.local_decls, tcx).ty.is_ref()
            });
            if has_ref_field {
                short_circuit_branches.insert(branch);
            }
        }
    }
    // A drawn short circuit is a conditional of its own: its left operand's
    // test enters the right operand (arm 0) or skips it (arm 1), as an `if`
    // without `else` would. The tests and their successors are MIR's; the
    // operand an instruction belongs to is its source scope's. (The
    // single-source renderer only: the default renderer keeps its own
    // short-circuit drawing, byte for byte.)
    if !short_circuit_branches.is_empty() {
        use rustc_hir::{ExprKind, Node};
        // (The drawn short circuit whose operand `side` (0 left, 1 right)
        // contains the instruction at `at`, through no other conditional.)
        let operand_of = |at: Location| -> Option<(rustc_hir::HirId, usize)> {
            let id = body.location_to_hir_id(at);
            let mut child = id;
            for (parent, node) in tcx.hir_parent_iter(id) {
                match node {
                    Node::Expr(e) => match e.kind {
                        ExprKind::Binary(_, lhs, rhs) if short_circuit_branches.contains(&parent) => {
                            if child == lhs.hir_id { return Some((parent, 0)); }
                            if child == rhs.hir_id { return Some((parent, 1)); }
                            return None;
                        }
                        ExprKind::If(..) | ExprKind::Match(..) | ExprKind::Closure(..) | ExprKind::Loop(..) => return None,
                        _ => {}
                    },
                    Node::Item(_) | Node::TraitItem(_) | Node::ImplItem(_) => return None,
                    _ => {}
                }
                child = parent;
            }
            None
        };
        for exit in switches.iter_mut().filter(|e| e.branch.is_none() && !body[e.edge.switch.block].is_cleanup) {
            let Some((branch, 0)) = operand_of(exit.edge.switch) else { continue };
            let first = body[exit.edge.successor].statements.iter()
                .position(|st| !matches!(st.kind, StatementKind::StorageLive(_) | StatementKind::StorageDead(_) | StatementKind::Nop))
                .unwrap_or(body[exit.edge.successor].statements.len());
            exit.arm = match operand_of(Location { block: exit.edge.successor, statement_index: first }) {
                Some((b, 1)) if b == branch => Some(0),
                Some((b, 0)) if b == branch => continue,
                _ => Some(1),
            };
            exit.branch = Some(branch);
        }
    }

    let _ = column_name;
    ColumnsData {
        columns,
        column_info,
        private_scope_fields,
        synth,
        short_circuit_branches,
    }
}
