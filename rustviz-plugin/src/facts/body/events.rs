//! Stage 6 of `body_facts`: staging definitions, storage/scope-end setup,
//! temporary collection, and per-location statement + terminator event scanning.

use super::*;
use super::holder_ends::DropCtx;
use super::holders::HoldersData;
use super::loans::LoansData;
use super::polonius::PoloniusData;
use super::setup::{BodyEnv, CallAndLenderFlags, ColumnsData, FlowCursors};

/// Collected event-scanning artifacts consumed by state evaluation, legs/rows, and `BodyFacts`.
pub(super) struct EventsData<'tcx> {
    pub(super) scope_partials: BTreeMap<usize, Vec<(Option<Span>, PlaceId, PartialDrop)>>,
    pub(super) binding_sources: Vec<BindingSource>,
    pub(super) residual_drops: Vec<ResidualDrop>,
    pub(super) scope_ends: ScopeEnds,
    pub(super) storage_entries: Vec<Location>,
    pub(super) temps: Vec<TempInfo>,
    pub(super) synthetic_places: BTreeMap<PlaceId, Place<'tcx>>,
    pub(super) synthetic_locals: BTreeSet<Local>,
    pub(super) synthetic_cleanup: SyntheticCleanup,
    pub(super) argument_drops: BTreeMap<Local, bool>,
    pub(super) terminal_calls: BTreeMap<Local, Vec<(Span, usize)>>,
    pub(super) terminal_points: BTreeMap<Span, BTreeSet<Location>>,
    pub(super) writes: BTreeMap<Span, Vec<AssignmentWrite>>,
    pub(super) checked_drops: BTreeSet<(Location, PlaceId)>,
    pub(super) drop_flags: BTreeSet<Location>,
    pub(super) drop_part_flags: BTreeSet<(Location, String)>,
    pub(super) emptied_box_drops: BTreeSet<(Occurrence, String)>,
    pub(super) temp_drop_inputs: BTreeMap<Location, Vec<(Location, bool)>>,
}

/// Immutable lookup tables prepared by Stage 6a and read by Stages 6b, 6c, and 6d.
struct EventLookups<'bwf, 'tcx> {
    definitions: BTreeMap<Local, Option<TempDefinition<'bwf, 'tcx>>>,
    vec_payloads: BTreeMap<Local, Option<&'bwf [Operand<'tcx>]>>,
    exposed: ExposedTemps,
    live_storage: BTreeSet<Local>,
    declared_storage: BTreeSet<Local>,
    storage_entries: Vec<Location>,
    folded: BTreeMap<Location, Vec<(Span, Location, bool, (BasicBlock, BasicBlock))>>,
    synthetic_places: BTreeMap<PlaceId, Place<'tcx>>,
    synthetic_locals: BTreeSet<Local>,
    leg_entries: BTreeMap<Span, BTreeSet<BasicBlock>>,
    no_glue_args: Vec<Local>,
    replacement_sites: BTreeMap<Location, Vec<Location>>,
}

/// Mutable event accumulators updated during Stages 6b, 6c, and 6d.
struct EventsAccum {
    scope_partials: BTreeMap<usize, Vec<(Option<Span>, PlaceId, PartialDrop)>>,
    binding_sources: Vec<BindingSource>,
    residual_drops: Vec<ResidualDrop>,
    scope_ends: ScopeEnds,
    temps: BTreeMap<Local, TempInfo>,
    synthetic_cleanup: SyntheticCleanup,
    argument_drops: BTreeMap<Local, bool>,
    terminal_calls: BTreeMap<Local, Vec<(Span, usize)>>,
    terminal_points: BTreeMap<Span, BTreeSet<Location>>,
    writes: BTreeMap<Span, Vec<AssignmentWrite>>,
    checked_drops: BTreeSet<(Location, PlaceId)>,
    drop_flags: BTreeSet<Location>,
    drop_part_flags: BTreeSet<(Location, String)>,
    emptied_box_drops: BTreeSet<(Occurrence, String)>,
    temp_drop_inputs: BTreeMap<Location, Vec<(Location, bool)>>,
}

impl<'bwf, 'tcx> EventLookups<'bwf, 'tcx> {
    /// Follows single-definition staging locals back to their source place.
    fn source_place(&self, env: &BodyEnv<'_, 'bwf, 'tcx>, mut p: Place<'tcx>) -> Option<Place<'tcx>> {
        let tcx = env.tcx;
        let cx = env.cx;
        let definitions = &self.definitions;
        let _ = &self.exposed;
    let mut seen = BTreeSet::new();
    while !cx.is_user(p) && seen.insert(p.local) {
        let (op, suffix) = match definitions.get(&p.local).copied().flatten()? {
            TempDefinition::Value(Rvalue::Use(op)) => (op, &p.projection[..]),
            TempDefinition::Value(Rvalue::Aggregate(kind, ops)) if matches!(**kind, AggregateKind::Tuple) => {
                let (ProjectionElem::Field(f, _), rest) = p.projection.split_first()? else { return None };
                (ops.get(*f)?, rest)
            }
            _ => return None,
        };
        p = op.place()?.project_deeper(suffix, tcx);
    }
    cx.is_user(p).then_some(p)

    }

    /// Collects the element operand slice stored into a `vec!` staging buffer.
    fn vec_elements(&self, mut buffer: Place<'tcx>) -> Option<&'bwf [Operand<'tcx>]> {
        let definitions = &self.definitions;
        let vec_payloads = &self.vec_payloads;
        let exposed = &self.exposed;
    let mut seen = BTreeSet::new();
    while let Some(local) = buffer.as_local().filter(|&l| seen.insert(l) && !exposed.0.contains(&l)) {
        match definitions.get(&local).copied().flatten()? {
            TempDefinition::VecBuffer => return vec_payloads.get(&local).copied().flatten(),
            TempDefinition::Value(Rvalue::Use(Operand::Move(source))) => buffer = *source,
            _ => return None,
        }
    }
    None

    }

    /// Resolves staged aggregate/box/vec/tuple source places behind `place`.
    fn staged_sources(&self, env: &BodyEnv<'_, 'bwf, 'tcx>, place: Place<'tcx>) -> Vec<(Place<'tcx>, ResidualStaging)> {
        let tcx = env.tcx;
        let body = env.body;
        let cx = env.cx;
        let ty_info = |ty: Ty<'tcx>| env.ty_info(ty);
        let definitions = &self.definitions;
        let exposed = &self.exposed;
        let vec_elements = |buffer: Place<'tcx>| self.vec_elements(buffer);
    let mut work = vec![(place, ResidualStaging::Operand)];
    let mut seen = std::collections::HashSet::new();
    let mut sources = Vec::new();
    while let Some((p, staging)) = work.pop() {
        if !seen.insert((p, staging)) || !ty_info(p.ty(&body.local_decls, tcx).ty).1 { continue; }
        if cx.is_user(p) {
            if column_projection(body, p, 0) { sources.push((p, staging)); }
            continue;
        }
        if exposed.0.contains(&p.local) { continue; }
        let Some(def) = definitions.get(&p.local).copied().flatten() else { continue };
        let mut follow = |op: &Operand<'tcx>, suffix, staging| {
            if let Operand::Move(source) = op {
                work.push((source.project_deeper(suffix, tcx), staging));
            }
        };
        match def {
            TempDefinition::Value(Rvalue::Use(op)) => follow(op, p.projection, staging),
            TempDefinition::Value(Rvalue::Repeat(op, len))
                if p.projection.is_empty() && len.try_to_target_usize(tcx) == Some(1) =>
            {
                follow(op, &[], ResidualStaging::Constructed);
            }
            TempDefinition::Value(Rvalue::Aggregate(kind, ops)) => {
                let mut projection = &p.projection[..];
                match **kind {
                    AggregateKind::Tuple | AggregateKind::Array(_) => {}
                    AggregateKind::Adt(did, variant, ..) => {
                        let adt = tcx.adt_def(did);
                        if adt.is_union() || adt.has_dtor(tcx) { continue; }
                        if !projection.is_empty() && adt.is_enum() {
                            let [ProjectionElem::Downcast(_, v), rest @ ..] = projection else { continue };
                            if *v != variant { continue; }
                            projection = rest;
                        }
                    }
                    _ => continue,
                }
                match projection {
                    [] => ops.iter().for_each(|op| follow(op, &[], ResidualStaging::Constructed)),
                    [ProjectionElem::Field(field, _), rest @ ..] => {
                        if let Some(op) = ops.get(*field) { follow(op, rest, staging); }
                    }
                    _ => {}
                }
            }
            TempDefinition::Box(source) if p.projection.is_empty() => work.push((source, ResidualStaging::Constructed)),
            TempDefinition::Vec(buffer) if p.projection.is_empty() => {
                if let Some(ops) = vec_elements(buffer) {
                    ops.iter().for_each(|op| follow(op, &[], ResidualStaging::Constructed));
                }
            }
            _ => {}
        }
    }
    sources

    }

    /// Stage 6b2: splits incoming early-exit inputs from the ordinary continuation for
    /// a storage or return boundary of `local` at `loc`.
    #[allow(clippy::type_complexity)]
    fn boundary_inputs(
        &self,
        env: &BodyEnv<'_, 'bwf, 'tcx>,
        local: Local,
        loc: Location,
    ) -> Vec<(Vec<Location>, bool, Option<(Span, Location, Option<Location>)>)> {
        let body = env.body;
        let rt_body = env.rt_body;
        let cx = env.cx;
        let runs = env.runs;
        let executes = env.executes;
        let folded = &self.folded;
        let scope_site = |at: Location| env.scope_site(at);
        let runtime_locations = |loc: Location| env.runtime_locations(loc);
        let executed_successors = |loc: Location| env.executed_successors(loc);
        let drop_route = |loc: Location, exits: &[(usize, Location)]| env.drop_route(loc, exits);
        let _ = (runs, executed_successors, drop_route);
    let mut out = Vec::new();
    let exit = cx.rows.exit_site.get(&loc).copied();
    let shared = cx.rows.shared_exits.get(&loc).map(Vec::as_slice).unwrap_or_default();
    let folded = folded.get(&loc).map(Vec::as_slice).unwrap_or_default();
    let source = |at| (scope_site(at), at, None);
    for &(site, input, exclusive, (from, to)) in folded {
        if !shared.iter().any(|(_, at)| scope_site(*at) == site) && exit.map(scope_site) != Some(site) {
            out.push((runtime_locations(input).collect(), !exclusive, Some((site, body.terminator_loc(from), Some(to.start_location())))));
        }
    }
    for &(_, at) in shared {
        out.push((runtime_locations(at).collect(), true, Some(source(at))));
    }
    if cx.rows.exit_only.contains(&loc) || folded.iter().any(|e| e.2) || drop_route(loc, shared) == DropRoute::ExitOnly { return out; }
    if shared.is_empty() && folded.is_empty() {
        out.push((runtime_locations(loc).collect(), false, exit.map(source)));
    } else {
        let exits = shared.iter().flat_map(|(_, at)| runtime_locations(*at)).collect();
        let edges = folded.iter().map(|e| e.3).collect();
        let mut incoming: Vec<_> = runtime_locations(loc)
            .flat_map(|at| continuing_drop_inputs(&rt_body, local, at, &exits, &edges, &executes)).collect();
        incoming.sort();
        incoming.dedup();
        if !incoming.is_empty() { out.push((incoming, true, exit.map(source))); }
    }
    out

    }

    /// Maps an assignment target `place` to its `WriteColumn`, if any.
    fn write_column(&self, env: &BodyEnv<'_, 'bwf, 'tcx>, place: Place<'tcx>) -> Option<WriteColumn> {
        let tcx = env.tcx;
        let body = env.body;
        let cx = env.cx;
    cx.names.root(place).filter(|(_, skip, _)| column_projection(body, place, *skip))?;
    let payload = if let Some(ProjectionElem::Deref) = place.projection.last() {
        let prefix = &place.projection[..place.projection.len() - 1];
        let owner = Place::from(place.local).project_deeper(prefix, tcx);
        owner.ty(&body.local_decls, tcx).ty.is_box().then_some(owner)
    } else {
        None
    };
    Some(WriteColumn {
        name: cx.name(payload.unwrap_or(place))?,
        #[cfg(test)]
        payload: payload.is_some(),
    })

    }
}

/// Records a `?` residual-path drop for `place` at `at` (and any staged sources).
#[allow(clippy::too_many_arguments)]
fn record_residual<'bwf, 'tcx>(
    env: &BodyEnv<'_, 'bwf, 'tcx>,
    cols: &ColumnsData<'tcx>,
    drop_ctx: &DropCtx<'_, 'bwf, 'tcx>,
    lookups: &EventLookups<'bwf, 'tcx>,
    residual_drops: &mut Vec<ResidualDrop>,
    rt: &mut Flow<'_, '_, 'tcx>,
    place: Place<'tcx>,
    site: Span,
    at: Location,
    after: bool,
) {
    let tcx = env.tcx;
    let body = env.body;
    let typing_env = env.typing_env;
    let cx = env.cx;
    let rt_md = env.rt_md;
    let columns = &cols.columns;
    let synth = &cols.synth;
    let ty_info = |ty: Ty<'tcx>| env.ty_info(ty);
    let runtime_locations = |loc: Location| env.runtime_locations(loc);
    let rest_how = |rt: &mut Flow<'_, '_, 'tcx>, at: &[Location], after: bool, top: MovePathIndex| drop_ctx.rest_how(rt, at, after, top);
    let staged_sources = |place: Place<'tcx>| lookups.staged_sources(env, place);
    let _ = runtime_locations;
    let LookupResult::Exact(root) = rt_md.rev_lookup.find(place.as_ref()) else { return };
    let at: Vec<_> = runtime_locations(at).collect();
    if at.is_empty() { return; }
    let how = rest_how(rt, &at, after, root);
    residual_drops.push(ResidualDrop {
        local: place.local, site, path: cx.is_user(place).then(|| cx.name(place)).flatten(),
        how, staged: None, staged_temp: None,
    });
    if !cx.is_user(place) {
        // Some arguments already own the moved operand when a later
        // argument's question mark exits. The staged value's drop
        // is described on the source column.
        if how == DropHow::Drops {
            for (source, staging) in staged_sources(place) {
                let ty = tcx.erase_and_anonymize_regions(source.ty(&body.local_decls, tcx).ty);
                residual_drops.push(ResidualDrop {
                    local: source.local, site, path: cx.name(source), how,
                    staged: Some((staging, staged_drop_kind(tcx, ty, typing_env))), staged_temp: Some(place.local),
                });
            }
        }
        return;
    }
    for (_, field, path) in columns.iter().chain(synth).filter(|(_, p, _)| {
        p.local == place.local && p.projection.len() > place.projection.len()
            && p.projection.starts_with(place.projection)
            && p.projection[place.projection.len()..].iter().all(|p| matches!(p, ProjectionElem::Field(..) | ProjectionElem::Deref))
    }) {
        if !ty_info(field.ty(&body.local_decls, tcx).ty).1 { continue; }
        let field_how = match rt_md.rev_lookup.find(field.as_ref()) {
            LookupResult::Exact(path) => rest_how(rt, &at, after, path),
            LookupResult::Parent(Some(parent)) => {
                // An untracked field holds a value exactly when its
                // nearest tracked parent is initialized.
                let state = rt.state(&at, after, parent);
                match (state.may_init, state.may_uninit) {
                    (true, false) => DropHow::Drops,
                    (true, true) => DropHow::DropsIfInit,
                    _ => DropHow::NothingToDrop,
                }
            }
            LookupResult::Parent(None) => continue,
        };
        residual_drops.push(ResidualDrop { local: place.local, site, path: Some(path.clone()), how: field_how, staged: None, staged_temp: None });
    }

}

/// Stage 6b1: records scope-end facts (`scope_ends` and `argument_drops`) for `local` ending at `loc`.
#[allow(clippy::too_many_arguments)]
fn record_scope<'a, 'bwf, 'tcx>(
    env: &BodyEnv<'a, 'bwf, 'tcx>,
    cols: &ColumnsData<'tcx>,
    drop_ctx: &DropCtx<'a, 'bwf, 'tcx>,
    source_slots: &'a crate::facts::holder_path::HolderPath<'a, 'tcx>,
    stores: &'a crate::facts::repoints::IncomingStores<'a, 'tcx>,
    lookups: &EventLookups<'bwf, 'tcx>,
    argument_drops: &mut BTreeMap<Local, bool>,
    scope_ends: &mut ScopeEnds,
    rt: &mut Flow<'_, '_, 'tcx>,
    local: Local,
    loc: Location,
    sites: &[Location],
    after: bool,
    site: Option<Span>,
    storage: bool,
) {
    let tcx = env.tcx;
    let body = env.body;
    let typing_env = env.typing_env;
    let cx = env.cx;
    let rt_body = env.rt_body;
    let rt_md = env.rt_md;
    let rt_moved_entry = env.rt_moved_entry;
    let rt_unassigned_entry = env.rt_unassigned_entry;
    let dom = rt_body.basic_blocks.dominators();
    let columns = &cols.columns;
    let synth = &cols.synth;
    let private_scope_fields = &cols.private_scope_fields;
    let ty_info = |ty: Ty<'tcx>| env.ty_info(ty);
    let original_location = |loc: Location| env.original_location(loc);
    let rest_how = |rt: &mut Flow<'_, '_, 'tcx>, at: &[Location], after: bool, top: MovePathIndex| drop_ctx.rest_how(rt, at, after, top);
    let remaining = |rt: &mut Flow<'_, '_, 'tcx>, at: &[Location], after: bool, top: MovePathIndex| drop_ctx.remaining(rt, at, after, top);
    let box_has_allocation = |ty: Ty<'tcx>| drop_ctx.box_has_allocation(ty);
    let scope_tests_flag = |rt: &mut Flow<'_, '_, 'tcx>, at: &[Location], after: bool, loc: Location, place: Place<'tcx>| drop_ctx.scope_tests_flag(rt, at, after, loc, place);
    let partial_drops = |rt: &mut Flow<'_, '_, 'tcx>, at: &[Location], after: bool, drop_at: Option<Location>, top: MovePathIndex, early_exit: bool| drop_ctx.partial_drops(rt, at, after, drop_at, top, early_exit);
    let leg_entries = &lookups.leg_entries;
    if sites.is_empty() { return; }
    if !storage && site.is_none() && !cx.names.locals.contains_key(&local)
        && body.args_iter().any(|arg| arg == local)
    {
        if let LookupResult::Exact(root) = rt_md.rev_lookup.find(Place::from(local).as_ref()) {
            let whole = rest_how(rt, sites, after, root) == DropHow::Drops;
            argument_drops.entry(local).and_modify(|all| *all &= whole).or_insert(whole);
        }
    }
    // Test the executable copies of both the arm entry and the end.
    let legs = scope_legs(dom, &leg_entries, sites);
    let boundary = cx.r.line_hi(cx.r.span_of(loc));
    let row = site.map_or(boundary, |span| cx.r.line_lo(span));
    let mut parts = match rt_md.rev_lookup.find(Place::from(local).as_ref()) {
        LookupResult::Exact(root) => {
            let mut inputs = sites.iter().map(|at| partial_drops(rt, std::slice::from_ref(at), after, (!storage).then_some(loc), root, false));
            let mut common = inputs.next().unwrap_or_default();
            for input in inputs { common.retain(|part| input.contains(part)); }
            common
        }
        _ => Vec::new(),
    };
    for (_, place, name) in columns.iter().chain(synth).chain(private_scope_fields).filter(|(_, p, _)| p.local == local) {
        if place.iter_projections().any(|(prefix, elem)| elem == ProjectionElem::Deref
            && !prefix.ty(&body.local_decls, tcx).ty.is_box()) { continue; }
        let needs_drop = ty_info(place.ty(&body.local_decls, tcx).ty).1;
        let (path, exact) = match rt_md.rev_lookup.find(place.as_ref()) {
            LookupResult::Exact(p) => (p, true),
            LookupResult::Parent(Some(p)) => (p, false),
            LookupResult::Parent(None) => continue,
        };
        let state = rt.state(sites, after, path);
        if rt.unwind_from.is_some() && !state.may_init { continue; }
        let input = match sites {
            [_] if site.is_none() && rt.unwind_from.is_none() => {
                let effect = Occurrence { at: loc, exit: None, successor: cx.r.real_succs(loc).into_iter().next() };
                let incoming = stores.preds.get(&loc).and_then(|preds| {
                    let &[from] = preds.as_slice() else { return None };
                    (from.block == loc.block).then_some(SegmentPoint::Edge { from, to: loc })
                });
                ScopeInput::Normal { effect, incoming }
            }
            [input] if site.is_some() && rt.unwind_from.is_none() => {
                let input = original_location(*input);
                ScopeInput::Exit(if after { SegmentPoint::After(input) } else { SegmentPoint::Before(input) })
            }
            _ => ScopeInput::Unlocated,
        };
        let mut end = ScopeEnd {
            place: PlaceId::new(tcx, *place),
            effect_locations: BTreeSet::from([loc]),
            inputs: BTreeSet::from([input]),
            definitely_initialized: state.word() == "own",
            optional_unwind: rt.unwind_from.is_some_and(|at| matches!(&body[at.block].terminator().kind,
                TerminatorKind::Call { target, func, .. } if func.const_fn_def().is_none()
                    || target.is_some() && !closure_has_no_return(tcx, func))),
            partial: parts.iter().position(|(p, _)| *p == PlaceId::new(tcx, *place)).map(|i| parts.swap_remove(i).1),
            array: None, legs: legs.clone(), span: cx.r.span_of(loc), boundary, row, site, effect: ScopeDrop::Storage, flag: false, flag_on_some_paths: false,
            fieldless_on_exit: site.is_some() && state.may_init && rt.unwind_from.is_none()
                && sites.iter().all(|&at| source_slots.fieldless_at(original_location(at), after, *place)),
            may_have_empty_variant: match place.ty(&body.local_decls, tcx).ty.kind() {
                TyKind::Adt(def, args) if def.is_enum() && !def.has_dtor(tcx) => def.variants().iter()
                    .any(|variant| variant.fields.iter().all(|field| !ty_info(field.ty(tcx, args)).1)),
                _ => false,
            },
            field_order: place.projection.iter().filter_map(|e| match e {
                ProjectionElem::Field(f, _) => Some(f.index()), _ => None,
            }).collect(),
            moved: false, unassigned: false, has_value: state.may_init, loop_exits: None,
            box_contents_need_drop: place.ty(&body.local_decls, tcx).ty.boxed_ty().map(|ty| ty_info(ty).1),
            box_has_allocation: box_has_allocation(place.ty(&body.local_decls, tcx).ty),
            payload_moved: exact && state.may_init && state.payload_moved, payload_maybe: exact && state.may_init && state.payload_maybe,
        };
        if needs_drop && !storage {
            // (Elaboration's own walk, `remaining`: a struct whose only
            // missing part is an inactive variant's payload keeps its
            // per-part wording below, "No value inside p.a remains to
            // drop here. p.b is dropped"; an enum is made whole there.)
            end.effect = if exact {
                ScopeDrop::from_how(remaining(rt, sites, after, path))
            } else {
                match (state.may_init, state.may_uninit) {
                    (true, true) => ScopeDrop::Conditional,
                    (true, false) => ScopeDrop::Whole,
                    _ => ScopeDrop::Empty,
                }
            };
            let ty = place.ty(&body.local_decls, tcx).ty;
            if exact && state.may_init && !state.may_uninit {
                if matches!(ty.kind(), TyKind::Array(..)) && drop_how(&state) == DropHow::DropsRest {
                    end.array = scope_array(tcx, rt, sites, after, path, name, &rt_moved_entry);
                    if end.array.as_ref().is_some_and(|parts| parts.conditional.is_empty() && parts.left.is_empty()) {
                        end.effect = ScopeDrop::Empty;
                    }
                } else if end.effect == ScopeDrop::Remaining && ty.ty_adt_def().is_some_and(|d| d.is_enum())
                    && payloads_gone(tcx, rt, sites, after, path, typing_env) {
                    end.effect = ScopeDrop::Empty;
                }
            }
            if end.effect == ScopeDrop::Remaining {
                // Ignore no-glue fields and inactive variant bits (e.g. Err on a failed let Ok).
                let missing: BTreeSet<_> = state.sub_moved.iter().chain(&state.sub_maybe).copied()
                    .filter(|&p| ty_info(rt_md.move_paths[p].place.ty(&body.local_decls, tcx).ty).1).collect();
                if missing.is_empty() {
                    end.effect = ScopeDrop::Whole;
                } else if !sites.iter().any(|&at| {
                    let moved = may_after(&rt_moved_entry, &|st, l| moved_transfer(&rt_md, &rt_body, st, l), at, after);
                    !moved.is_disjoint(&missing)
                }) {
                    // (Nothing was moved on any path here: an enum, or
                    // a struct with no per-part detail to give (txfix4:
                    // w.r is Err in the `else` of `let W { r: Ok(n), t }
                    // = w`), is dropped whole. A struct whose detail
                    // says why, "No value inside p.a remains to drop
                    // here. p.b is dropped", keeps it.)
                    if ty.ty_adt_def().is_some_and(|d| d.is_enum()) {
                        end.effect = ScopeDrop::Whole;
                        end.partial = None;
                    } else if end.partial.is_none() {
                        end.effect = ScopeDrop::Whole;
                    }
                }
            }
            // An opened enum still has a discriminant even when its
            // last payload has gone. Only the projected operations
            // in the exact drop ladder can retain a scope destructor.
            if matches!(body[loc.block].terminator().kind,TerminatorKind::Drop{..}) &&
                body.terminator_loc(loc.block)==loc && drop_ctx.elaboration().affects(tcx,loc,*place,rt,sites,after)==Some(false) {
                end.effect=ScopeDrop::Empty;
            }
            // A shared, guarded drop instruction need not execute for
            // each input. Preserve its guard on the shared scope mark.
            if exact && state.may_init && state.may_uninit && end.effect==ScopeDrop::Empty &&
                site.is_none() && drop_ctx.elaboration().runs(loc,*place)==Some(true) {
                end.effect=ScopeDrop::Conditional;
            }
            end.flag = scope_tests_flag(rt, sites, after, loc, *place);
            if state.may_uninit {
                for &at in sites {
                    end.moved |= may_after(&rt_moved_entry, &|st, l| moved_transfer(&rt_md, &rt_body, st, l), at, after).contains(&path);
                    end.unassigned |= may_after(&rt_unassigned_entry, &|st, l| unassigned_transfer(&rt_md, &rt_body, st, l), at, after).contains(&path);
                }
            }
        }
        scope_ends.insert(local, name, end);
    }

}

/// Stage 6a: builds single-definition staging maps, storage/declaration sets, folded
/// scope exits, temporary ownership metadata, synthetic places, and arm leg entries.
#[allow(clippy::too_many_arguments)]
fn prepare_event_scan<'bwf, 'tcx>(
    env: &BodyEnv<'_, 'bwf, 'tcx>,
    flags: &CallAndLenderFlags,
    pol_data: &PoloniusData<'tcx>,
    loans_data: &mut LoansData<'_, 'tcx>,
    holders_data: &HoldersData<'tcx>,
    cursors: &mut FlowCursors<'_, 'bwf, 'tcx>,
) -> (EventLookups<'bwf, 'tcx>, EventsAccum) {
    let tcx = env.tcx;
    let bwf = env.bwf;
    let body = env.body;
    let def_id = env.def_id;
    let cx = env.cx;
    let rt_body = env.rt_body;
    let switches = env.switches;
    let checked = env.checked;
    let executes = env.executes;
    let exclusive_edges = &flags.exclusive_edges;
    let temp_holders = std::mem::take(&mut loans_data.temp_holders);
    let iterators = &holders_data.iterators;
    let mut rt = &mut cursors.rt;
    let ty_info = |ty: Ty<'tcx>| env.ty_info(ty);
    let for_iter = |l: Local| pol_data.for_iter(l);
    let executes_at = |block| env.executes_at(block);
    let executed_successors = |loc: Location| env.executed_successors(loc);
    let issuance_path = |at: Location| env.issuance_path(exclusive_edges, at);
    let runtime_locations = |loc: Location| env.runtime_locations(loc);
    let _ = (checked, executes_at, executed_successors, issuance_path);
    let scope_partials: BTreeMap<_, Vec<_>> = BTreeMap::new();
    let binding_sources = Vec::new();
    // Resolve staging locals through single definitions. A projected
    // write is ambiguous except for rustc's initialization of a vec!
    // buffer, which is only followed through its conversion to Vec.
    let mut definitions = BTreeMap::new();
    let mut vec_payloads = BTreeMap::new();
    let vec_buffers: std::collections::HashSet<_> = body.basic_blocks.iter().filter_map(|b| cx.r.vec_buffer(b.terminator())).collect();
    let vec_conversion = tcx.get_diagnostic_item(rustc_span::Symbol::intern("box_assume_init_into_vec_unsafe"));
    let box_new = tcx.get_diagnostic_item(rustc_span::sym::box_new);
    for data in body.basic_blocks.iter() {
        for st in &data.statements {
            if let StatementKind::Assign(asg) = &st.kind {
                if !cx.names.locals.contains_key(&asg.0.local) {
                    let dest = asg.0;
                    if vec_buffers.contains(&Place::from(dest.local)) && dest.projection.first() == Some(&ProjectionElem::Deref) {
                        let buffer = body.local_decls[dest.local].ty.boxed_ty().unwrap();
                        let payload = match &asg.1 {
                            Rvalue::Aggregate(kind, ops) if matches!(**kind, AggregateKind::Array(_))
                                && matches!(buffer.kind(), TyKind::Adt(_, args)
                                    if args.type_at(0) == dest.ty(&body.local_decls, tcx).ty) => Some(ops.raw.as_slice()),
                            _ => None,
                        };
                        vec_payloads.entry(dest.local).and_modify(|def| *def = None).or_insert(payload);
                        continue;
                    }
                    definitions.entry(asg.0.local).and_modify(|def| *def = None)
                        .or_insert(asg.0.projection.is_empty().then_some(TempDefinition::Value(&asg.1)));
                }
            }
        }
        if let TerminatorKind::Call { func, args, destination, .. } = &data.terminator().kind {
            let def = match (destination.as_local(), func.const_fn_def(), args.as_ref()) {
                (Some(_), _, _) if vec_buffers.contains(destination) => Some(TempDefinition::VecBuffer),
                (Some(_), Some((id, _)), [arg]) => match arg.node {
                    Operand::Move(p) if Some(id) == box_new => Some(TempDefinition::Box(p)),
                    Operand::Move(p) if Some(id) == vec_conversion => Some(TempDefinition::Vec(p)),
                    _ => None,
                },
                _ => None,
            };
            definitions.entry(destination.local).and_modify(|prev| *prev = None).or_insert(def);
        }
    }

    let mut exposed = ExposedTemps::default();
    Visitor::visit_body(&mut exposed, body);
    // A local ends its owned fields. An untracked field inherits its
    // ancestor's shallow init bit. Dropping a reference leaves its referent.
    let mut scope_ends = ScopeEnds::default();
    if matches!(tcx.def_kind(def_id), rustc_hir::def::DefKind::Fn | rustc_hir::def::DefKind::AssocFn)
        && tcx.asyncness(def_id).is_async()
    {
        // The wrapper constructs the future before its first MIR edge.
        // Pre-elaboration MIR can still contain a drop of the now-empty argument.
        let entry = &body[Location::START.block];
        scope_ends.future_arguments = entry.statements.iter().filter_map(|stmt| {
            let StatementKind::Assign(assign) = &stmt.kind else { return None };
            let Rvalue::Aggregate(kind, operands) = &assign.1 else { return None };
            (assign.0.as_local() == Some(RETURN_PLACE) && matches!(**kind, AggregateKind::Coroutine(..)))
                .then_some(operands)
        }).flatten().filter_map(|operand| {
            let Operand::Move(place) = operand else { return None };
            place.as_local().filter(|local| body.args_iter().any(|arg| arg == *local))
        }).collect();
    }
    let tree = tcx.region_scope_tree(def_id.expect_local());
    #[expect(clippy::iter_over_hash_type, reason = "the one-to-one declaration map is inverted into a BTreeMap")]
    for (&id, &local) in &cx.names.bindings.declarations {
        if let Some(scope) = tree.var_scope(id.local_id) {
            let span = scope.span(tcx, tree);
            scope_ends.boundaries.insert(local, span);
        }
    }
    let mut live_storage: BTreeSet<_> = body.args_iter().collect();
    let mut declared_storage = BTreeSet::new();
    let mut storage_entries = Vec::new();
    for (bb, data) in body.basic_blocks.iter_enumerated() {
        for (statement_index, stmt) in data.statements.iter().enumerate() {
            if let StatementKind::StorageLive(local) = stmt.kind {
                if checked.contains(&bb) { declared_storage.insert(local); }
                if executes_at(bb) {
                    live_storage.insert(local);
                    if scope_ends.boundaries.contains_key(&local) {
                        storage_entries.push(Location { block: bb, statement_index });
                    }
                }
            }
            if let StatementKind::StorageDead(local) = stmt.kind {
                if checked.contains(&bb) && !executes_at(bb)
                    && scope_ends.boundaries.get(&local).is_some_and(|span| stmt.source_info.span.hi() == span.hi())
                {
                    scope_ends.unreached_boundaries.insert(local);
                }
            }
        }
    }
    // After an unconditional transfer, rustc can retain a debug binding
    // without emitting any storage statements for it in borrowck MIR.
    scope_ends.unreachable.extend(scope_ends.boundaries.keys().copied()
        .filter(|l| !live_storage.contains(l)).map(|l| (l, declared_storage.contains(&l))));
    let executing = executes.clone();
    let mut folded = folded_scope_exits(tcx, &rt_body, &switches, &executing, body);
    // A creation belongs to a branch when only that switch edge can reach
    // its MIR location. Decisions outside the extending let do not count.
    let conditional_creation = |init, sites: &[Location]| {
        let Some((&first, rest)) = sites.split_first() else { return false };
        issuance_path(first).iter().any(|edge| executed_successors(edge.switch).len() > 1
            && switches.iter().find(|s| s.edge == *edge).and_then(|s| s.branch)
                .is_some_and(|branch| branch == init || tcx.hir_parent_id_iter(branch).any(|p| p == init))
            && rest.iter().all(|&at| issuance_path(at).contains(edge)))
    };
    let runtime_sites = |at| runtime_locations(at).collect::<Vec<_>>();
    let temps = temporaries::collect(&cx, &mut rt, runtime_sites,
        conditional_creation, temp_holders, for_iter);
    let mut synthetic_places = temporaries::synthetic_places(&cx, &temps, bwf.borrow_set.location_map()
        .values().map(|borrow| borrow.borrowed_place()));
    for &iterator in iterators {
        let place = Place::from(iterator);
        synthetic_places.insert(PlaceId::new(tcx, place), place);
    }
    let synthetic_locals: BTreeSet<_> = synthetic_places.keys().map(|place| place.local).collect();
    let synthetic_cleanup = SyntheticCleanup::new();
    folded.retain(|at, exits| {
        let block = &rt_body[at.block];
        let local = match block.statements.get(at.statement_index).map(|s| &s.kind) {
            Some(StatementKind::StorageDead(local)) => *local,
            None => match block.terminator().kind { TerminatorKind::Drop { place, .. } => place.local, _ => return false },
            _ => return false,
        };
        // An earlier nested scope may have its own drop on the way to
        // the jump. It is already dead when the jump executes.
        let scope = scope_ends.boundaries.get(&local).copied().or_else(|| temps.get(&local)?.scope);
        exits.retain(|(site, _, _, _)| scope.is_some_and(|s| s.contains(*site)));
        !exits.is_empty()
    });
    let mut leg_entries = BTreeMap::<Span, BTreeSet<_>>::new();
    let spans = switches.iter().filter_map(|s| {
        let (owner, index) = (s.branch?, s.arm?);
        let (_, targets) = exclusive_edges.iter().find(|(edge, _)| *edge == s.edge)?;
        let span = match tcx.hir_node(owner) {
            rustc_hir::Node::Expr(e) => match e.kind {
                rustc_hir::ExprKind::If(_, yes, no) => if index == 0 { yes.span } else { no?.span },
                rustc_hir::ExprKind::Match(_, arms, _) => arms.get(index)?.body.span,
                _ => return None,
            },
            rustc_hir::Node::LetStmt(stmt) if index == 0 => stmt.els?.span,
            _ => return None,
        };
        Some((span, targets))
    });
    for (span, targets) in spans {
        leg_entries.entry(span).or_default().extend(targets);
    }

    let _ = &mut rt;
    let argument_drops = BTreeMap::<Local, bool>::new();
    // Arguments have no StorageDead. Return ends their storage.
    let no_glue_args: Vec<_> = body.args_iter().filter(|arg| cx.names.locals.contains_key(arg)
        && !ty_info(body.local_decls[*arg].ty).1).collect();
    let terminal_calls = BTreeMap::<Local, Vec<(Span, usize)>>::new();
    let terminal_points = BTreeMap::<Span, BTreeSet<Location>>::new();
    let writes = BTreeMap::<Span, Vec<AssignmentWrite>>::new();
    let mut replacement_sites = BTreeMap::<Location, Vec<Location>>::new();
    for (bb, data) in body.basic_blocks.iter_enumerated() {
        if data.is_cleanup { continue; }
        let TerminatorKind::Drop { place, target, replace, .. } = data.terminator().kind else { continue };
        if let Some(store) = replacement_store(body, place, target).filter(|store|
            replace || body.source_info(*store).span == data.terminator().source_info.span) {
            replacement_sites.entry(store).or_default().push(body.terminator_loc(bb));
        }
    }
    let write_column = |place: Place<'tcx>| {
        cx.names.root(place).filter(|(_, skip, _)| column_projection(body, place, *skip))?;
        let payload = if let Some(ProjectionElem::Deref) = place.projection.last() {
            let prefix = &place.projection[..place.projection.len() - 1];
            let owner = Place::from(place.local).project_deeper(prefix, tcx);
            owner.ty(&body.local_decls, tcx).ty.is_box().then_some(owner)
        } else {
            None
        };
        Some(WriteColumn {
            name: cx.name(payload.unwrap_or(place))?,
            #[cfg(test)]
            payload: payload.is_some(),
        })
    };

    let _ = write_column;
    let lookups = EventLookups {
        definitions,
        vec_payloads,
        exposed,
        live_storage,
        declared_storage,
        storage_entries,
        folded,
        synthetic_places,
        synthetic_locals,
        leg_entries,
        no_glue_args,
        replacement_sites,
    };
    let accum = EventsAccum {
        scope_partials,
        binding_sources,
        residual_drops: Vec::new(),
        scope_ends,
        temps,
        synthetic_cleanup,
        argument_drops,
        terminal_calls,
        terminal_points,
        writes,
        checked_drops:BTreeSet::new(),
        drop_flags: BTreeSet::new(),
        drop_part_flags: BTreeSet::new(),
        emptied_box_drops: BTreeSet::new(),
        temp_drop_inputs: BTreeMap::new(),
    };
    (lookups, accum)
}

/// Stage 6c: scans a single row location's MIR statement (assignments, binding sources,
/// moves, copies, inits, repoints, and `StorageDead` scope ends). Returns `true` when the
/// location is handled (or non-running) and terminator scanning should be skipped.
#[allow(clippy::too_many_arguments)]
fn scan_row_statement_events<'a, 'bwf, 'tcx>(
    env: &BodyEnv<'a, 'bwf, 'tcx>,
    cols: &ColumnsData<'tcx>,
    pol_data: &PoloniusData<'tcx>,
    holders_data: &HoldersData<'tcx>,
    projected_stores: &BTreeMap<Location, &Installation<'tcx>>,
    source_slots: &'a crate::facts::holder_path::HolderPath<'a, 'tcx>,
    stores: &'a crate::facts::repoints::IncomingStores<'a, 'tcx>,
    drop_ctx: &DropCtx<'a, 'bwf, 'tcx>,
    lookups: &EventLookups<'bwf, 'tcx>,
    loans_data: &mut LoansData<'_, 'tcx>,
    cursors: &mut FlowCursors<'a, 'bwf, 'tcx>,
    accum: &mut EventsAccum,
    loc: Location,
) -> bool {
    let tcx = env.tcx;
    let bwf = env.bwf;
    let body = env.body;
    let cx = env.cx;
    let runs = env.runs;
    let executes = env.executes;
    #[cfg(test)]
    let columns = &cols.columns;
    #[cfg(test)]
    let synth = &cols.synth;
    let rt_body = env.rt_body;
    let rt_md = env.rt_md;
    let move_data = env.move_data;
    let moved_entry = env.moved_entry;
    let unassigned_entry = env.unassigned_entry;
    let table = bwf.location_table.as_ref();
    let published = &holders_data.published;
    let executes_at = |block| env.executes_at(block);
    let runtime_locations = |loc: Location| env.runtime_locations(loc);
    let executed_successors = |loc: Location| env.executed_successors(loc);
    let ty_info = |ty: Ty<'tcx>| env.ty_info(ty);
    let drop_route = |loc: Location, exits: &[(usize, Location)]| env.drop_route(loc, exits);
    let rest_how = |rt: &mut Flow<'_, '_, 'tcx>, at: &[Location], after: bool, top: MovePathIndex| drop_ctx.rest_how(rt, at, after, top);
    let emptied_box = |rt: &mut Flow<'_, '_, 'tcx>, at: &[Location], after: bool, place: Place<'tcx>, how: DropHow| drop_ctx.emptied_box(rt, at, after, place, how);
    let partial_drops = |rt: &mut Flow<'_, '_, 'tcx>, at: &[Location], after: bool, drop_at: Option<Location>, top: MovePathIndex, early_exit: bool| drop_ctx.partial_drops(rt, at, after, drop_at, top, early_exit);
    let held_by = |local: Local, p: Point| pol_data.held_by(local, p);
    let held_by_place = |place: Place<'tcx>, p: Point| pol_data.held_by_place(env, place, p);
    let mut rt = &mut cursors.rt;
    let flow = &mut cursors.flow;
    let evs = &mut loans_data.evs;
    let binding_loans = &mut loans_data.binding_loans;
    let replacement_sites = &lookups.replacement_sites;
    let live_storage = &lookups.live_storage;
    let declared_storage = &lookups.declared_storage;
    let storage_entries = &lookups.storage_entries;
    let write_column = |place: Place<'tcx>| lookups.write_column(env, place);
    let source_place = |p: Place<'tcx>| lookups.source_place(env, p);
    let boundary_inputs = |local, loc| lookups.boundary_inputs(env, local, loc);
    let EventsAccum {
        scope_partials,
        binding_sources,
        writes,
        argument_drops,
        scope_ends,
        ..
    } = accum;
    let mut record_scope = |rt: &mut Flow<'_, '_, 'tcx>, local: Local, loc: Location, sites: &[Location], after: bool, site: Option<Span>, storage: bool| {
        record_scope(env, cols, drop_ctx, source_slots, stores, lookups, argument_drops, scope_ends, rt, local, loc, sites, after, site, storage);
    };
    let _ = (declared_storage, drop_route, live_storage, move_data, moved_entry, rt_body, rt_md, storage_entries, unassigned_entry, executes, table, published, projected_stores, executed_successors, held_by, held_by_place, rest_how, emptied_box, partial_drops);
    let data = &body.basic_blocks[loc.block];
    let statement = data.statements.get(loc.statement_index);
    if let Some((st, asg)) = statement.and_then(|st| match &st.kind {
        StatementKind::Assign(asg) => Some((st, asg)), _ => None,
    }) {
        let (lhs, rv) = &**asg;
        if !data.is_cleanup && (cx.is_user(*lhs) || lhs.is_indirect()) {
            let resolved = resolve_write_deref(tcx, body, *lhs);
            let dest = write_column(resolved);
            let drop_at = replacement_sites.get(&loc).and_then(|sites| match sites.as_slice() {
                [at] => Some(*at),
                _ => None,
            });
            let previous_option = drop_at.and_then(|at| {
                let mut sites = runtime_locations(at).map(|site|
                    crate::facts::runtime::previous_option(tcx, &rt_body, site, *lhs, &executes, &rt_md));
                let first = sites.next()??;
                sites.all(|option| option == Some(first)).then_some(first)
            });
            let replacing = drop_at.and_then(|at| {
                let sites: Vec<_> = runtime_locations(at).collect();
                if sites.is_empty() { return None; }
                let exact = |place: Place<'tcx>| match rt_md.rev_lookup.find(place.as_ref()) {
                    LookupResult::Exact(path) => Some(path),
                    LookupResult::Parent(_) => None,
                };
                let how = if previous_option.is_some() { DropHow::NothingToDrop }
                    else { exact(*lhs).map_or(DropHow::Drops, |path| rest_how(&mut rt, &sites, false, path)) };
                let contents_gone = emptied_box(&mut rt, &sites, false, *lhs, how);
                let how = if contents_gone { DropHow::Drops } else { how };
                #[cfg(test)]
                let fields = if how == DropHow::NothingToDrop || contents_gone || dest.is_none() {
                    Vec::new()
                } else {
                    columns.iter().chain(synth).filter_map(|(_, field, _)| {
                        if same_place(*field, resolved) || !place_under(*field, resolved)
                            || !ty_info(field.ty(&body.local_decls, tcx).ty).1 {
                            return None;
                        }
                        let column = write_column(*field)?;
                        if column.payload { return None; }
                        let kind = if same_place(resolved, *lhs) {
                            match rt_md.rev_lookup.find(field.as_ref()) {
                                LookupResult::Exact(path) => rest_how(&mut rt, &sites, false, path),
                                LookupResult::Parent(Some(parent)) => {
                                    let st = rt.state(&sites, false, parent);
                                    match (st.may_init, st.may_uninit) {
                                        (true, false) => DropHow::Drops,
                                        (true, true) => DropHow::DropsIfInit,
                                        _ => DropHow::NothingToDrop,
                                    }
                                }
                                LookupResult::Parent(None) => how,
                            }
                        } else { how };
                        (kind != DropHow::NothingToDrop).then_some(column)
                    }).collect()
                };
                Some(ReplacementDrop {
                    how,
                    #[cfg(test)]
                    fields,
                })
            });
            let span = st.source_info.span.with_parent(None);
            writes.entry(span).or_default().push(AssignmentWrite {
                at: loc, row: cx.rows.event_row.get(&loc).copied().unwrap_or_else(|| cx.row_of(loc)),
                runs: executes_at(loc.block),
                copy: ty_info(lhs.ty(&body.local_decls, tcx).ty).0, direct: same_place(resolved, *lhs),
                dest,
                #[cfg(test)]
                drop_at,
                replacing,
            });
        }
        if cx.names.locals.contains_key(&lhs.local) && lhs.projection.is_empty() {
            let source = match rv {
                Rvalue::Use(op) => op.place().and_then(source_place),
                Rvalue::Ref(_, _, p) => source_place(*p),
                _ => None,
            };
            let fixed_array_copy = if matches!(rv, Rvalue::Use(Operand::Copy(_))) && body.local_decls[lhs.local].ty.is_ref() {
                source.and_then(|p| stores.slot_before(loc, p)).and_then(|p| cx.names.fixed_array_slot(tcx, body, p))
            } else {
                None
            };
            binding_sources.push(BindingSource {
                fixed_array_copy,
                location: loc, row: cx.row_of(loc), runs: runs.contains(&loc.block),
                declaration: lhs.local,
                site: st.source_info.span,
            });
        }
    }
    if !runs.contains(&loc.block) { return true; }
    if let Some(st) = statement {
        let in_macro = cx.macro_at(loc);
        match &st.kind {
            StatementKind::Assign(asg) => {
                let (lhs, rv) = &**asg;
                let mut ops: Vec<&Operand<'tcx>> = Vec::new();
                match rv {
                    Rvalue::Use(o) | Rvalue::Cast(_, o, _) | Rvalue::UnaryOp(_, o) | Rvalue::Repeat(o, _) => ops.push(o),
                    Rvalue::BinaryOp(_, ab) => {
                        ops.push(&ab.0);
                        ops.push(&ab.1);
                    }
                    Rvalue::Aggregate(_, os) => ops.extend(os.iter()),
                    _ => {}
                }
                for o in ops {
                    match o {
                        Operand::Move(p) if cx.is_user(*p) => {
                            let to = cx.dest_name(*lhs, loc, 0);
                            let path = cx.name(*p).unwrap_or_default();
                            // A move out of `*r` is a copy of a reference's target
                            // only for Box (others can't be moved out of).
                            let through_ref = p.projection.first() == Some(&ProjectionElem::Deref)
                                && !body.local_decls[p.local].ty.is_box()
                                && cx.names.locals.contains_key(&p.local);
                            if !through_ref {
                                push(evs, cx.place_ev(loc, *p, Fact::Move { path, to, in_macro: in_macro.clone() }));
                            }
                        }
                        // A part of a temporary moved into a variable (`let
                        // Some(x) = make_o().opt else ..`): named by the
                        // temporary's source text.
                        Operand::Move(p)
                            if !p.projection.is_empty()
                                && p.local != RETURN_PLACE
                                && p.local.index() > body.arg_count
                                && !body.local_decls[p.local].is_user_variable()
                                && !body.local_decls[p.local].source_info.span.from_expansion()
                                // (A `Copy` value is copied, not moved: `n = (_t.0)` of
                                // a checked `+`'s `(usize, bool)` is arithmetic.)
                                && !ty_info(p.ty(&body.local_decls, tcx).ty).0
                                && cx.is_user(*lhs) =>
                        {
                            let sp = body.local_decls[p.local].source_info.span;
                            if let Ok(text) = tcx.sess.source_map().span_to_snippet(sp) {
                                let path = cx.names.name_in_temp(body, *p, text.trim().to_string());
                                let to = cx.dest_name(*lhs, loc, 0);
                                push(evs, cx.place_ev(loc, *p, Fact::Move { path, to, in_macro: in_macro.clone() }));
                            }
                        }
                        Operand::Copy(p) if cx.is_user(*p) => {
                            // An operand of arithmetic or a comparison is
                            // copied to compute it, not into the result's
                            // place.
                            let to = if matches!(rv, Rvalue::BinaryOp(..) | Rvalue::UnaryOp(..)) {
                                "<operand>".to_string()
                            } else {
                                cx.dest_name(*lhs, loc, 0)
                            };
                            let path = cx.name(*p).unwrap_or_default();
                            push(evs, cx.place_ev(loc, *p, Fact::Copy { path, to, in_macro: in_macro.clone() }));
                        }
                        _ => {}
                    }
                }
                let lhs_col = cx.names.root(*lhs).is_some_and(|(_, skip, _)| column_projection(body, *lhs, skip));
                // Repoint is about the storage slot even when it has
                // no column of its own, as for a fixed array element.
                if let Some(this) = projected_stores.get(&loc) {
                    let holder = if lhs_col {
                        cx.name(*lhs)
                    } else {
                        cx.names.fixed_array_slot(tcx, body, this.place).map(|(_, _, label)| label)
                    };
                    if let Some(holder) = holder {
                        let mut installed = this.loans.clone();
                        if let Some(t) = table {
                            let current = held_by_place(*lhs, t.mid_index(loc));
                            let prior = held_by_place(*lhs, t.start_index(loc));
                            installed.extend(this.retained.keys().copied().filter(|id| current.contains(id) && !prior.contains(id)));
                            if installed.is_empty() && !this.complete {
                                installed.extend(current.difference(&prior).copied().filter(|id| published.contains(id)));
                            }
                        }
                        push(evs, cx.place_ev(loc, *lhs, Fact::Repoint {
                            definitions: Vec::new(), maybe_uninitialized: false, reaching: None, holder,
                            old: Vec::new(), new: installed.into_iter().collect(),
                        }));
                    }
                }
                if lhs_col {
                    let path = cx.name(*lhs).unwrap_or_default();
                    let from = match rv {
                        _ if assigned_none(tcx, body, loc, *lhs, rv) => "Option::None".into(),
                        Rvalue::Use(Operand::Move(p) | Operand::Copy(p)) => cx.name(*p).unwrap_or_else(|| "<value>".into()),
                        Rvalue::Ref(_, k, p) => format!(
                            "&{}{}",
                            if matches!(k, BorrowKind::Mut { .. }) { "mut " } else { "" },
                            cx.name(*p).unwrap_or_else(|| "<temp>".into())
                        ),
                        Rvalue::Aggregate(..) => "<aggregate>".into(),
                        Rvalue::Use(Operand::Constant(_)) => "<const>".into(),
                        _ => "<value>".into(),
                    };
                    let (reassign, maybe_had) = match move_data.rev_lookup.find(lhs.as_ref()) {
                        LookupResult::Exact(mpi) => {
                            let at = before_reassign_drop(body, loc, *lhs);
                            let s = flow.state(&at, false, mpi).word();
                            (s != "unassigned", s == "maybe" || s == "moved")
                        }
                        // (txfix14: a place move paths don't track, a union's
                        // field `d.a = 3`: a store into the place its parent
                        // already holds when the parent is initialized; it
                        // gives that place no value of its own, D's or a
                        // resource.)
                        LookupResult::Parent(Some(parent)) if !lhs.projection.is_empty() => {
                            let s = flow.state(&[loc], false, parent).word();
                            (matches!(s, "own" | "partly"), false)
                        }
                        LookupResult::Parent(_) => (false, false),
                    };
                    if body.local_decls[lhs.local].ty.is_ref() && reassign && lhs.projection.is_empty() {
                        if let Some(t) = table {
                            // (Untracked loans too: `r = "y"`, `r6 = r5`.)
                            let held = |p: Point| -> Vec<usize> {
                                held_by(lhs.local, p).into_iter().filter(|l| published.contains(l)).collect()
                            };
                            let f = Fact::Repoint { definitions: Vec::new(), maybe_uninitialized: false, reaching: None, holder: path.clone(), old: held(t.start_index(loc)), new: held(t.mid_index(loc)) };
                            push(evs, cx.place_ev(loc, *lhs, f));
                        }
                    }
                    if !reassign && lhs.projection.is_empty() {
                        if let Some(t) = table {
                            let ids: Vec<_> = held_by(lhs.local, t.mid_index(loc)).into_iter()
                                .filter(|l| published.contains(l)).collect();
                            if !ids.is_empty() { binding_loans.entry(lhs.local).or_insert_with(BTreeMap::new).insert(loc, ids); }
                        }
                    }
                    push(evs, cx.place_ev(loc, *lhs, Fact::Init { path, from, reassign, maybe_had }));
                } else if cx.is_user(*lhs) {
                    // A write through a reference or into an element
                    // (`*r = x`, `v[i] = x`): the place gets a new value
                    // (its old one was dropped just before); the
                    // reference still points to the same place.
                    let from = match rv {
                        Rvalue::Use(Operand::Move(p) | Operand::Copy(p)) => cx.name(*p).unwrap_or_else(|| "<value>".into()),
                        Rvalue::Use(Operand::Constant(_)) => "<const>".into(),
                        _ => "<value>".into(),
                    };
                    let path = cx.name(*lhs).unwrap_or_default();
                    push(evs, cx.place_ev(loc, *lhs, Fact::Init { path, from, reassign: true, maybe_had: false }));
                }
            }
            StatementKind::StorageDead(l) if cx.names.locals.contains_key(l) => {
                let (copy, needs_drop, _) = ty_info(body.local_decls[*l].ty);
                if !needs_drop {
                    for (inputs, after, site) in boundary_inputs(*l, loc) {
                        record_scope(&mut rt, *l, loc, &inputs, after, site.map(|s| s.0), true);
                    }
                    let note = if copy { "copy: nothing to drop" } else { "no drop glue" };
                    let ev = cx.place_ev(loc, Place::from(*l), Fact::ScopeEnd { path: cx.names.locals[l].clone(), note });
                    if let LookupResult::Exact(top) = rt_md.rev_lookup.find(Place::from(*l).as_ref()) {
                        let site = cx.rows.exit_site.get(&loc).map(|&at| cx.r.exit_span(at));
                        scope_partials.entry(ev.0).or_default().extend(
                            partial_drops(&mut rt, &runtime_locations(loc).collect::<Vec<_>>(), false, None, top, false).into_iter().map(|(place, parts)| (site, place, parts)));
                    }
                    push(evs, ev);
                }
            }
            _ => {}
        }
        return true;
    }

    let _ = (&mut rt, flow, binding_loans, scope_partials);
    false
}

/// Stage 6d1: scans a single row location's non-Drop MIR terminators (cleanup ladders,
/// never-returning calls, `Return`, and `Call` argument moves/copies/unwinds) and dispatches
/// `TerminatorKind::Drop` to `scan_row_drop_terminator`.
#[allow(clippy::too_many_arguments)]
fn scan_row_terminator_events<'a, 'bwf, 'tcx>(
    env: &BodyEnv<'a, 'bwf, 'tcx>,
    cols: &ColumnsData<'tcx>,
    pol_data: &PoloniusData<'tcx>,
    source_slots: &'a crate::facts::holder_path::HolderPath<'a, 'tcx>,
    stores: &'a crate::facts::repoints::IncomingStores<'a, 'tcx>,
    drop_ctx: &DropCtx<'a, 'bwf, 'tcx>,
    lookups: &EventLookups<'bwf, 'tcx>,
    loans_data: &mut LoansData<'_, 'tcx>,
    cursors: &mut FlowCursors<'a, 'bwf, 'tcx>,
    accum: &mut EventsAccum,
    loc: Location,
) {
    let tcx = env.tcx;
    let body = env.body;
    let cx = env.cx;
    let skipped_closure_returns = env.skipped_closure_returns;
    let move_data = env.move_data;
    let rt_md = env.rt_md;
    let rt_moved_entry = env.rt_moved_entry;
    let executes_at = |block| env.executes_at(block);
    let runtime_locations = |loc: Location| env.runtime_locations(loc);
    let runtime_sites = |at: Location| env.runtime_sites(at);
    let ty_info = |ty: Ty<'tcx>| env.ty_info(ty);
    let rest_how = |rt: &mut Flow<'_, '_, 'tcx>, at: &[Location], after: bool, top: MovePathIndex| drop_ctx.rest_how(rt, at, after, top);
    let emptied_box = |rt: &mut Flow<'_, '_, 'tcx>, at: &[Location], after: bool, place: Place<'tcx>, how: DropHow| drop_ctx.emptied_box(rt, at, after, place, how);
    let tests_flag = |loc: Location, place: Place<'tcx>| drop_ctx.tests_flag(loc, place);
    let boundary_inputs = |local, loc| lookups.boundary_inputs(env, local, loc);
    let no_glue_args = &lookups.no_glue_args;
    let data = &body.basic_blocks[loc.block];
    let mut rt = &mut cursors.rt;
    let storage = &mut cursors.storage;
    let flow = &mut cursors.flow;
    let evs = &mut loans_data.evs;
    let never_return_drops = &mut loans_data.never_return_drops;
    let mut drop_args = None;
    {
        let EventsAccum {
            scope_ends,
            temps,
            argument_drops,
            terminal_calls,
            terminal_points,
            drop_flags,
            emptied_box_drops,
            ..
        } = accum;
        let mut record_scope = |rt: &mut Flow<'_, '_, 'tcx>, local: Local, loc: Location, sites: &[Location], after: bool, site: Option<Span>, storage: bool| {
            record_scope(env, cols, drop_ctx, source_slots, stores, lookups, argument_drops, scope_ends, rt, local, loc, sites, after, site, storage);
        };
    // The cleanup ladder is entered on an unwind edge, before a
    // call's return destination is initialized. A Drop which owns
    // nothing cannot panic. Aborting never enters these blocks.
    let temp_cleanup = match &data.terminator().kind {
        TerminatorKind::Call { unwind: UnwindAction::Cleanup(bb), .. } if !skipped_closure_returns.contains_key(&loc.block)
            && scope_call_can_unwind(tcx, body, loc, &mut Vec::new()) => Some(*bb),
        TerminatorKind::Assert { unwind: UnwindAction::Cleanup(bb), .. } => Some(*bb),
        TerminatorKind::Drop { unwind: UnwindAction::Cleanup(bb), place, .. }
            if ty_info(place.ty(body, tcx).ty).1 && match rt_md.rev_lookup.find(place.as_ref()) {
                LookupResult::Exact(path) => temporaries::remainder(tcx, &mut rt, &runtime_locations(loc).collect::<Vec<_>>(), false, path, None).value != TempValue::Empty,
                LookupResult::Parent(Some(path)) => rt.state(&runtime_locations(loc).collect::<Vec<_>>(), false, path).may_init,
                LookupResult::Parent(None) => true,
            } => Some(*bb),
        _ => None,
    };
    if let Some(start) = temp_cleanup.filter(|_| executes_at(loc.block) && tcx.sess.panic_strategy().unwinds()) {
        rt.unwind_from = Some(loc);
        for (at, place) in cleanup_drops(body, start) {
            if cx.is_user(place) && ty_info(place.ty(body, tcx).ty).1 {
                let sites = runtime_sites(loc);
                let retained = drop_ctx.elaboration().affects(tcx,at,place,&mut rt,&sites,true)!=Some(false);
                let how = if !retained { DropHow::NothingToDrop } else { match rt_md.rev_lookup.find(place.as_ref()) {
                    LookupResult::Exact(path) => rest_how(&mut rt, &sites, true, path),
                    LookupResult::Parent(_) => DropHow::Drops,
                }};
                let mut event = cx.place_ev(loc, place, Fact::Drop {
                    path: cx.name(place).unwrap_or_default(), how, at_reassign: false,
                    early_exit: None, also_on_exits: Vec::new(),
                });
                event.1.occurrence = Occurrence { at, exit: Some(loc), successor: Some(start.start_location()) };
                event.1.drop_route = DropRoute::Unwind;
                if emptied_box(&mut rt, &sites, true, place, how) { emptied_box_drops.insert((event.1.occurrence, cx.name(place).unwrap_or_default())); }
                if tests_flag(at, place) { drop_flags.insert(at); }
                event.1.order = cx.rows.order(at);
                push(evs, event);
            } else if let Some(temp) = temps.get_mut(&place.local) {
                let edge = Some((body.source_info(loc).span.source_callsite(), loc, Some(start.start_location())));
                if let Some(event) = temporaries::drop_event(&cx, &mut rt, temp, at, place, &runtime_sites(loc), true,
                    edge, DropRoute::Unwind, tests_flag(at, place), false, &rt_moved_entry) { push(evs, event); }
            }
        }
        rt.unwind_from = None;
    }
    // rgap2 (D29): a call that never returns and can't unwind
    // (`process::exit`, a `-> !` function that loops forever) keeps its
    // cleanup edge in MIR, though it never takes it: what that cleanup
    // would drop is what each place still holds there, which is never
    // dropped (`BodyFacts::never_return_drops`).
    let never_cleanup = match &data.terminator().kind {
        TerminatorKind::Call { target: None, unwind: UnwindAction::Cleanup(bb), .. } if temp_cleanup.is_none() => Some(*bb),
        _ => None,
    };
    if let Some(start) = never_cleanup.filter(|_| executes_at(loc.block)) {
        rt.unwind_from = Some(loc);
        for (_, place) in cleanup_drops(body, start) {
            if !place.projection.is_empty() || !cx.is_user(place) || !ty_info(place.ty(body, tcx).ty).1 { continue; }
            let how = match rt_md.rev_lookup.find(place.as_ref()) {
                LookupResult::Exact(path) => rest_how(&mut rt, &runtime_sites(loc), true, path),
                LookupResult::Parent(_) => DropHow::Drops,
            };
            if how != DropHow::NothingToDrop { never_return_drops.insert((loc, place.local)); }
        }
        rt.unwind_from = None;
    }
    match &data.terminator().kind {
        TerminatorKind::Return => {
            for &arg in no_glue_args {
                for (inputs, after, site) in boundary_inputs(arg, loc) {
                    record_scope(&mut rt, arg, loc, &inputs, after, site.map(|s| s.0), true);
                }
            }
        }
        TerminatorKind::Call { args, destination, fn_span, func, unwind, .. } => {
            let f = cx.call_name(*fn_span, func, loc);
            let in_macro = cx.macro_of(*fn_span);
            for a in args.iter() {
                match &a.node {
                    Operand::Move(p) if cx.is_user(*p) => {
                        let path = cx.name(*p).unwrap_or_default();
                        push(evs, cx.place_ev(loc, *p, Fact::Move { path, to: format!("{}()", f), in_macro: in_macro.clone() }));
                    }
                    Operand::Copy(p) if cx.is_user(*p) => {
                        let path = cx.name(*p).unwrap_or_default();
                        push(evs, cx.place_ev(loc, *p, Fact::Copy { path, to: format!("{}()", f), in_macro: in_macro.clone() }));
                    }
                    _ => {}
                }
            }
            let dest_col = cx.names.root(*destination).is_some_and(|(_, skip, _)| column_projection(body, *destination, skip));
            if dest_col {
                let path = cx.name(*destination).unwrap_or_default();
                let (reassign, maybe_had) = match move_data.rev_lookup.find(destination.as_ref()) {
                    LookupResult::Exact(mpi) => {
                        let s = flow.state(&[loc], false, mpi).word();
                        (s != "unassigned", s == "maybe" || s == "moved")
                    }
                    LookupResult::Parent(_) => (false, false),
                };
                push(evs, cx.place_ev(loc, *destination, Fact::Init { path, from: format!("{}()", f), reassign, maybe_had }));
            }
            // A nonreturning call ends the picture even if it aborts or loops.
            // Store its location independently of executable unwinding drops.
            if matches!(data.terminator().kind, TerminatorKind::Call { target: None, .. }) {
                let site = body.source_info(loc).span.source_callsite();
                if executes_at(loc.block) {
                    terminal_points.entry(site.with_parent(None)).or_default().insert(loc);
                }
                storage.seek_before_primary_effect(loc);
                // An extended temporary can still hold its value on only
                // some incoming paths. Even an abort ends that column.
                for t in temps.values().filter(|t| t.extension.is_some()) {
                    let LookupResult::Exact(path) = rt_md.rev_lookup.find(Place::from(t.local).as_ref()) else { continue };
                    if !args.iter().any(|a| matches!(a.node, Operand::Move(p) if p == Place::from(t.local)))
                        && rt.state(&runtime_locations(loc).collect::<Vec<_>>(), false, path).may_init {
                        terminal_calls.entry(t.local).or_default().push((site, cx.r.line_lo(site)));
                    }
                }
                for &local in cx.names.locals.keys().filter(|l| storage.get().contains(**l)) {
                    terminal_calls.entry(local).or_default().push((site, cx.r.line_lo(site)));
                }
            }
            if !matches!(unwind, UnwindAction::Continue | UnwindAction::Cleanup(_))
                || !tcx.sess.panic_strategy().unwinds()
                || !executes_at(loc.block) || skipped_closure_returns.contains_key(&loc.block) { return; }
            if scope_call_can_unwind(tcx, body, loc, &mut Vec::new()) {
                rt.unwind_from = Some(loc);
                let site = Some(body.source_info(loc).span.source_callsite());
                let sites: Vec<_> = runtime_locations(loc).collect();
                storage.seek_before_primary_effect(loc);
                for &local in cx.names.locals.keys() {
                    if storage.get().contains(local) && !ty_info(body.local_decls[local].ty).1 {
                        record_scope(&mut rt, local, loc, &sites, true, site, true);
                    }
                }
                if let UnwindAction::Cleanup(start) = *unwind {
                    for (drop, place) in cleanup_drops(body, start) {
                        if place.projection.is_empty() && cx.names.locals.contains_key(&place.local) {
                            record_scope(&mut rt, place.local, drop, &sites, true, site, false);
                        }
                    }
                }
                rt.unwind_from = None;
            }

        }

            TerminatorKind::Drop { place, target, replace, .. } => {
                drop_args = Some((*place, *target, *replace));
            }
            _ => {}
        }
    }
    let _ = (&mut rt, storage, flow);
    if let Some((place, target, replace)) = drop_args {
        scan_row_drop_terminator(
            env, cols, pol_data, source_slots, stores, drop_ctx, lookups,
            loans_data, cursors, accum, loc, place, target, replace,
        );
    }
}

/// Stage 6d2: scans a `TerminatorKind::Drop` terminator (shared synthetic cleanup,
/// residual `?` drops, drop-flag elaboration, partial/field drops, and temporary drops).
#[allow(clippy::too_many_arguments)]
fn scan_row_drop_terminator<'a, 'bwf, 'tcx>(
    env: &BodyEnv<'a, 'bwf, 'tcx>,
    cols: &ColumnsData<'tcx>,
    pol_data: &PoloniusData<'tcx>,
    source_slots: &'a crate::facts::holder_path::HolderPath<'a, 'tcx>,
    stores: &'a crate::facts::repoints::IncomingStores<'a, 'tcx>,
    drop_ctx: &DropCtx<'a, 'bwf, 'tcx>,
    lookups: &EventLookups<'bwf, 'tcx>,
    loans_data: &mut LoansData<'_, 'tcx>,
    cursors: &mut FlowCursors<'a, 'bwf, 'tcx>,
    accum: &mut EventsAccum,
    loc: Location,
    place_val: Place<'tcx>,
    target_val: BasicBlock,
    replace_val: bool,
) {
    let place = &place_val;
    let target = &target_val;
    let replace = &replace_val;
    let tcx = env.tcx;
    let body = env.body;
    let typing_env = env.typing_env;
    let cx = env.cx;
    let executes = env.executes;
    let rt_body = env.rt_body;
    let rt_md = env.rt_md;
    let rt_moved_entry = env.rt_moved_entry;
    let data = &body.basic_blocks[loc.block];
    let runtime_locations = |loc: Location| env.runtime_locations(loc);
    let original_location = |loc: Location| env.original_location(loc);
    let drops_at_reassign = |place, target| env.drops_at_reassign(place, target);
    let drop_route = |loc: Location, exits: &[(usize, Location)]| env.drop_route(loc, exits);
    let try_span = |at: Location| env.try_span(at);
    let residual_site = |at: Location| env.residual_site(at);
    let residual_runs = |call: Location| env.residual_runs(call);
    let for_iter = |l: Local| pol_data.for_iter(l);
    let field_drops = |rt: &mut Flow<'_, '_, 'tcx>, at: &[Location], after: bool, top: MovePathIndex| drop_ctx.field_drops(rt, at, after, top);
    let rest_how = |rt: &mut Flow<'_, '_, 'tcx>, at: &[Location], after: bool, top: MovePathIndex| drop_ctx.rest_how(rt, at, after, top);
    let emptied_box = |rt: &mut Flow<'_, '_, 'tcx>, at: &[Location], after: bool, place: Place<'tcx>, how: DropHow| drop_ctx.emptied_box(rt, at, after, place, how);
    let tests_flag = |loc: Location, place: Place<'tcx>| drop_ctx.tests_flag(loc, place);
    let partial_drops = |rt: &mut Flow<'_, '_, 'tcx>, at: &[Location], after: bool, drop_at: Option<Location>, top: MovePathIndex, early_exit: bool| drop_ctx.partial_drops(rt, at, after, drop_at, top, early_exit);
    let boundary_inputs = |local, loc| lookups.boundary_inputs(env, local, loc);
    let synthetic_places = &lookups.synthetic_places;
    let synthetic_locals = &lookups.synthetic_locals;
    let mut rt = &mut cursors.rt;
    let evs = &mut loans_data.evs;
    let EventsAccum {
        scope_partials,
        residual_drops,
        scope_ends,
        temps,
        synthetic_cleanup,
        argument_drops,
        drop_flags,
        drop_part_flags,
        emptied_box_drops,
        temp_drop_inputs,
        ..
    } = accum;
    let mut record_residual = |rt: &mut Flow<'_, '_, 'tcx>, place: Place<'tcx>, site: Span, at: Location, after: bool| {
        record_residual(env, cols, drop_ctx, lookups, residual_drops, rt, place, site, at, after);
    };
    let mut record_scope = |rt: &mut Flow<'_, '_, 'tcx>, local: Local, loc: Location, sites: &[Location], after: bool, site: Option<Span>, storage: bool| {
        record_scope(env, cols, drop_ctx, source_slots, stores, lookups, argument_drops, scope_ends, rt, local, loc, sites, after, site, storage);
    };
    let _ = (typing_env, for_iter);
    let at_reassign = drops_at_reassign(*place, *target);
    let runtime = runtime_locations(loc).collect::<Vec<_>>();
    if runtime.is_empty() { return; }
    if synthetic_locals.contains(&place.local) {
        let children = synthetic_places.iter().filter(|(_, projected)| place_under(**projected, *place))
            .map(|(key, &projected)| (key, projected));
        for (key, inputs) in temporaries::shared_cleanup(tcx, &mut rt, *place, children,
            &runtime, &executes, original_location)
        {
            synthetic_cleanup.insert((loc, key), inputs);
        }
    }
    let early_exit = cx.rows.early_exit.get(&loc).map(|(r, _)| *r);
    let exit = cx.rows.exit_site.get(&loc).copied();
    let shared = cx.rows.shared_exits.get(&loc).map(Vec::as_slice).unwrap_or_default();
    if !at_reassign && matches!(data.terminator().kind, TerminatorKind::Drop { replace: false, .. })
        && place.projection.is_empty()
        && (cx.names.locals.contains_key(&place.local) || body.args_iter().any(|arg| arg == place.local)) {
        for (inputs, after, site) in boundary_inputs(place.local, loc) {
            record_scope(&mut rt, place.local, loc, &inputs, after, site.map(|s| s.0), false);
        }
    }
    if !at_reassign {
        if let Some((_, site)) = exit.and_then(residual_site).filter(|(call, _)| residual_runs(*call)) {
            record_residual(&mut rt, *place, site, loc, false);
        }
        for (_, at) in shared {
            if let Some((_, site)) = residual_site(*at).filter(|(call, _)| residual_runs(*call)) {
                record_residual(&mut rt, *place, site, *at, true);
            }
        }
    }
    if cx.is_user(*place) {
        let path = cx.name(*place).unwrap_or_default();
        let mut flagged_parts = Vec::new();
        // Keep borrowck's obligation separate from destructor dispatch.
        // A moved variant can still participate in checking the drop
        // of the enclosing enum even when no runtime operation remains.
        if !at_reassign && !data.is_cleanup && place.projection.is_empty()
            && env.bwf.location_table.as_ref().zip(env.bwf.input_facts.as_ref()).is_some_and(|(table,f)|
                f.var_dropped_at.iter().any(|&(l,k)|l==place.local && table.to_location(k)==loc))
        {
            if let LookupResult::Exact(top)=env.move_data.rev_lookup.find(place.as_ref()) {
                let root=cursors.flow.state(&[loc],false,top);
                if root.may_init && (!root.sub_maybe.is_empty() || !root.sub_moved.is_empty()) {
                    let no_glue=drop_ctx.elaboration().affects(tcx,loc,*place,&mut rt,&runtime,false)==Some(false);
                    let guarded_empty=no_glue && drop_ctx.elaboration().site(loc);
                    for m in descendants(env.move_data,top).into_iter().chain([top]) {
                        let q=env.move_data.move_paths[m].place;
                        if !q.ty(body,tcx).ty.needs_drop(tcx,typing_env){continue}
                        let boxed=matches!(q.projection[..],[ProjectionElem::Deref]|[ProjectionElem::Deref,ProjectionElem::Downcast(..)]);
                        let variant=matches!(q.projection[..],[ProjectionElem::Downcast(..)]|[ProjectionElem::Deref,ProjectionElem::Downcast(..)]);
                        let skipped_field=guarded_empty && matches!(q.projection[..],[ProjectionElem::Downcast(..),ProjectionElem::Field(..)]);
                        if !(no_glue && (q==*place || variant && !guarded_empty) || boxed || skipped_field) {continue}
                        let sub=cursors.flow.state(&[loc],false,m);
                        if q!=*place && !(sub.may_init && sub.may_uninit) {continue}
                        if !env.move_data.moves.iter().any(|mo| {
                            let taken=env.move_data.move_paths[mo.path].place;
                            taken!=*place && place_under(taken,q) && env.runs.contains(&mo.source.block)
                        }) {continue}
                        if accum.checked_drops.insert((loc,PlaceId::new(tcx,q))) && q!=*place {
                            if let Some(name)=cx.name(q){flagged_parts.push((q,name));}
                        }
                    }
                }
            }
        }
        // A maybe-initialized move path does not imply a flag test:
        // rustc can test a discriminant, open a product, or eliminate
        // the drop altogether. Read the actual tests and the operations
        // exclusively reachable through their initialized successors.
        if let Some(guarded)=drop_ctx.guarded_places(loc) {
            for &part in guarded {
                if same_place(*place,part) {
                    drop_flags.insert(loc);
                } else if place_under(part,*place) {
                    drop_part_flags.insert((loc,path.clone()));
                    // A guarded leaf also makes its product's
                    // drop conditional when the product itself may
                    // have moved. Retain the enclosing obligations,
                    // even if rustc opens them without testing another
                    // flag. Don't say the parent has a flag of its own.
                    // The leaf can exist only in drop elaboration.
                    // Walk its typed prefixes to find an exact MovePath
                    // in borrow checking, even in that case.
                    for n in place.projection.len()+1..part.projection.len() {
                        let q=Place::from(part.local).project_deeper(&part.projection[..n],tcx);
                        if !q.projection.iter().all(|e|matches!(e,ProjectionElem::Field(..))){break}
                        if let LookupResult::Exact(path)=env.move_data.rev_lookup.find(q.as_ref()) {
                            let state=cursors.flow.state(&[loc],false,path);
                            if state.may_init && state.may_uninit && q.ty(body,tcx).ty.needs_drop(tcx,typing_env) {
                                if let Some(name)=cx.name(q){
                                    drop_part_flags.insert((loc,name.clone()));
                                    flagged_parts.push((q,name));
                                }
                            }
                        }
                    }
                    if let Some(name)=cx.name(part) {
                        drop_part_flags.insert((loc,name.clone()));
                        flagged_parts.push((part,name));
                    }
                }
            }
        }
        let retained = drop_ctx.elaboration().affects(tcx,loc,*place,&mut rt,&runtime,false)!=Some(false);
        let how = if !retained { DropHow::NothingToDrop } else { match rt_md.rev_lookup.find(place.as_ref()) {
            LookupResult::Exact(mpi) => rest_how(&mut rt, &runtime, false, mpi),
            LookupResult::Parent(_) => DropHow::Drops,
        }};
        // lfJ (K15): an Option overwritten where every path into
        // the store gives it None or a moved-out value
        // (`runtime::previous_option`, as the replacement's
        // `ReplacementDrop` reads it) drops nothing: its payload
        // is "maybe uninitialized" only because None has none,
        // not because a part is still held.
        let previous_none = at_reassign && how != DropHow::NothingToDrop && !runtime.is_empty() && runtime.iter()
            .all(|&site| crate::facts::runtime::previous_option(tcx, &rt_body, site, *place, &executes, &rt_md).is_some());
        let projected_none=at_reassign && place.is_indirect() && !runtime.is_empty() &&
            runtime.iter().all(|&at|drop_ctx.elaboration().empty_option(tcx,&rt,at,*place));
        if projected_none && retained{accum.checked_drops.insert((loc,PlaceId::new(tcx,*place)));}
        let previous_none=previous_none || projected_none;
        let how = if previous_none { DropHow::NothingToDrop } else { how };
        let also_on_exits: Vec<usize> = shared.iter().map(|(r, _)| *r).collect();
        // A Box's contents are dropped before its allocation is
        // freed; a struct's summary drop comes before its fields'.
        let is_box = place.ty(&body.local_decls, tcx).ty.is_box();
        // The drop also runs on early exits that share it: each
        // exit gets its own on its row, with what the place (and
        // each part of it) holds when that path leaves (Q2: on
        // the exit's row).
        if let LookupResult::Exact(mpi) = rt_md.rev_lookup.find(place.as_ref()) {
            for (r, at) in shared {
                let edge = runtime_locations(*at).collect::<Vec<_>>();
                if edge.is_empty() { continue; }
                let how_there = if drop_ctx.elaboration().affects(tcx,loc,*place,&mut rt,&edge,true)!=Some(false) {rest_how(&mut rt, &edge, true, mpi)}else{DropHow::NothingToDrop};
                let (row, site) = try_span(*at).map_or_else(
                    || (*r, cx.r.exit_span(*at)),
                    |site| (cx.r.line_lo(site), site),
                );
                scope_partials.entry(row).or_default().extend(
                    partial_drops(&mut rt, &edge, true, Some(loc), mpi, true).into_iter()
                        .map(|(place, parts)| (Some(site), place, parts)));
                if how_there == DropHow::NothingToDrop {
                    continue;
                }
                let parts = field_drops(&mut rt, &edge, true, mpi);
                let mut items: Vec<_> = parts.into_iter().map(|(_, _, n, h, p)| (n, h, p)).collect();
                if is_box {
                    items.push((path.clone(), how_there, *place));
                } else {
                    items.insert(0, (path.clone(), how_there, *place));
                }
                for (n, h, dropped) in items {
                    let h=if drop_ctx.elaboration().affects(tcx,loc,dropped,&mut rt,&edge,true)==Some(false){DropHow::NothingToDrop}else{h};
                    let mut ev = cx.place_ev(loc, dropped, Fact::Drop { path: n.clone(), how: h, at_reassign: false, early_exit: Some(*r), also_on_exits: Vec::new() });
                    ev.0 = *r;
                    ev.1.col = cx.rows.col.get(at).copied().unwrap_or(0);
                    ev.1.arm = cx.rows.arm_of(*at);
                    // In the order MIR runs it on that path: after
                    // the exit's own drops of inner scopes (`t`
                    // before `s` at `return`), which come before it
                    // in the CFG; one copy per exit site.
                    ev.1.order = cx.rows.order(loc);
                    ev.1.display_location = *at;
                    ev.1.occurrence.exit = Some(*at);
                    if emptied_box(&mut rt, &edge, true, dropped, h) { emptied_box_drops.insert((ev.1.occurrence, n.clone())); }
                    push(evs, ev);
                }
            }
        }
        let parts = match rt_md.rev_lookup.find(place.as_ref()) {
            LookupResult::Exact(top) => field_drops(&mut rt, &runtime, false, top),
            LookupResult::Parent(_) => Vec::new(),
        };
        // Only early exits reach this drop: each has its own above.
        if !cx.rows.exit_only.contains(&loc) {
            let whole = (path, how, also_on_exits, *place);
            let mut items: Vec<_> = parts.into_iter().map(|(_, _, n, h, p)| (n, h, Vec::new(), p)).collect();
            // A runtime path can hold the complete aggregate even
            // when drop elaboration emitted a guarded field drop.
            for (part, name) in flagged_parts {
                if items.iter().any(|(_, _, _, place)| *place == part) { continue; }
                if let LookupResult::Exact(mpi) = rt_md.rev_lookup.find(part.as_ref()) {
                    let how = rest_how(&mut rt, &runtime, false, mpi);
                    items.push((name, how, Vec::new(), part));
                }
            }
            if is_box {
                items.push(whole);
            } else {
                items.insert(0, whole);
            }
            let route = drop_route(loc, shared);
            if !at_reassign {
                if let LookupResult::Exact(top) = rt_md.rev_lookup.find(place.as_ref()) {
                    let (row, site) = exit.and_then(try_span).map_or_else(
                        || (cx.rows.event_row[&loc], exit.map(|at| cx.r.exit_span(at))),
                        |site| (cx.r.line_lo(site), Some(site)),
                    );
                    scope_partials.entry(row).or_default().extend(
                        partial_drops(&mut rt, &runtime, false, Some(loc), top, exit.is_some()).into_iter()
                            .map(|(place, parts)| (site, place, parts)));
                }
            }
            for (n, h, also, dropped) in items {
                // (lfJ: nor do its parts, where the previous value
                // is None or moved out on every path.)
                let h = if previous_none || drop_ctx.elaboration().affects(tcx,loc,dropped,&mut rt,&runtime,false)==Some(false) { DropHow::NothingToDrop } else { h };
                let emptied = emptied_box(&mut rt, &runtime, false, dropped, h);
                let mut ev = cx.place_ev(loc, dropped, Fact::Drop { path: n.clone(), how: h, at_reassign, early_exit, also_on_exits: also });
                ev.1.drop_route = route;
                if emptied { emptied_box_drops.insert((ev.1.occurrence, n)); }
                push(evs, ev);
            }
        }
    } else if let Some(temp) = temps.get_mut(&place.local) {
        let inputs = boundary_inputs(place.local, loc);
        let ordinary = inputs.iter().any(|e| e.2.is_none());
        let exits = inputs.iter().any(|e| e.2.is_some());
        let route = match (ordinary, exits) {
            (true, true) => DropRoute::Shared,
            (_, true) => DropRoute::ExitOnly,
            _ => DropRoute::Normal,
        };
        let flag = tests_flag(loc, *place);
        // (D58.4: after a merge, what each incoming path leaves
        // the destructor to drop, for naming the paths it drops
        // on where its statement goes on another row.)
        if route == DropRoute::Normal && place.projection.is_empty() {
            if let LookupResult::Exact(path) = rt.md.rev_lookup.find(place.as_ref()) {
                let mir = rt.body;
                let edges = temporaries::shared_cleanup_edges(mir, *place, loc,
                    |from, to| executes.contains(&from) && real_successor_blocks(mir, from).contains(&to));
                let mut legs: Vec<(Location, bool)> = edges.iter().map(|&(from, _)| {
                    let left = temporaries::remainder(tcx, &mut rt, &[from], true, path, None);
                    (original_location(from), left.value != TempValue::Empty)
                }).collect();
                legs.sort();
                legs.dedup();
                if !legs.is_empty() { temp_drop_inputs.insert(loc, legs); }
            }
        }
        for (sites, after, exit) in inputs {
            if let Some(event) = temporaries::drop_event(&cx, &mut rt, temp, loc, *place,
                &sites, after, exit, route, flag, !at_reassign && !replace, &rt_moved_entry) {
                push(evs, event);
            }
        }
    }

    let _ = &mut rt;
}

/// Stage 6 driver: prepares staging/storage lookups, scans every row location's
/// statement and terminator events, and finalizes temporary drop line lists.
#[allow(clippy::too_many_arguments)]
pub(super) fn collect_row_events<'a, 'bwf, 'tcx>(
    env: &BodyEnv<'a, 'bwf, 'tcx>,
    flags: &CallAndLenderFlags,
    cols: &ColumnsData<'tcx>,
    pol_data: &PoloniusData<'tcx>,
    holders_data: &HoldersData<'tcx>,
    source_slots: &'a crate::facts::holder_path::HolderPath<'a, 'tcx>,
    stores: &'a crate::facts::repoints::IncomingStores<'a, 'tcx>,
    drop_ctx: &DropCtx<'a, 'bwf, 'tcx>,
    loans_data: &mut LoansData<'_, 'tcx>,
    cursors: &mut FlowCursors<'a, 'bwf, 'tcx>,
) -> EventsData<'tcx> {
    let body = env.body;
    let installations = &holders_data.installations;
    let projected_stores: BTreeMap<_, _> = installations.iter().filter_map(|install| {
        let at = install.occurrence.at;
        let StatementKind::Assign(write) = &body[at.block].statements.get(at.statement_index)?.kind else { return None };
        (!write.0.projection.is_empty() && write.0.projection.len() == install.place.projection.len())
            .then_some((at, install))
    }).collect();

    let (lookups, mut accum) = prepare_event_scan(env, flags, pol_data, loans_data, holders_data, cursors);
    for (&loc, _) in &env.cx.rows.row {
        if scan_row_statement_events(env, cols, pol_data, holders_data, &projected_stores, source_slots, stores, drop_ctx, &lookups, loans_data, cursors, &mut accum, loc) {
            continue;
        }
        scan_row_terminator_events(env, cols, pol_data, source_slots, stores, drop_ctx, &lookups, loans_data, cursors, &mut accum, loc);
    }
    let temps: Vec<_> = accum.temps.into_values().map(|mut t| {
        t.drop_lines.sort_unstable();
        t.drop_lines.dedup();
        t
    }).collect();
    EventsData {
        scope_partials: accum.scope_partials,
        binding_sources: accum.binding_sources,
        residual_drops: accum.residual_drops,
        scope_ends: accum.scope_ends,
        storage_entries: lookups.storage_entries,
        temps,
        synthetic_places: lookups.synthetic_places,
        synthetic_locals: lookups.synthetic_locals,
        synthetic_cleanup: accum.synthetic_cleanup,
        argument_drops: accum.argument_drops,
        terminal_calls: accum.terminal_calls,
        terminal_points: accum.terminal_points,
        writes: accum.writes,
        checked_drops:accum.checked_drops,
        drop_flags: accum.drop_flags,
        drop_part_flags: accum.drop_part_flags,
        emptied_box_drops: accum.emptied_box_drops,
        temp_drop_inputs: accum.temp_drop_inputs,
    }
}
