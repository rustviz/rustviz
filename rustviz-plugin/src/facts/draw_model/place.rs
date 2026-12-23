//! Named stages for `BodyModel::place`: constructs a single `PlaceModel`
//! (observations, boundaries, branch plan, lane plan, and cell table) from
//! MIR samples, state-table cells, and body-wide route metadata.
use crate::facts::availability::EmptyCause;
use super::*;
use crate::facts::table::ObservedCell;
mod break_loans;

/// Shared read-only inputs and precomputed row-mapping tables for building
/// one `PlaceModel` across the stages of `build_place`.
pub(super) struct PlaceInput<'a> {
    pub name: &'a str,
    pub column: RowPlanColumn<'a>,
    pub locals: &'a BTreeSet<Local>,
    pub samples: &'a [Sample],
    pub by_sample: &'a BTreeMap<usize, Vec<(String, EffectKind, Option<Local>)>>,
    pub ctx: &'a AttachCtx,
    pub fork_rows: &'a [(rustc_hir::HirId, usize)],
    pub extra: &'a [(usize, EffectKind, &'static str, Option<EffectIx>)],
    pub terminals: &'a [(usize, Vec<SourceArm>, SegmentPoint)],
    pub table: &'a StateTable,
    pub function: FunctionStart,
    pub joins_at: &'a dyn Fn(rustc_hir::HirId) -> Option<rustc_middle::mir::Location>,
    pub continuations: &'a [SourceArm],
    /// The function's, whether this place outlives the loop or not.
    pub all_continuations: &'a [SourceArm],
    pub rpo: &'a [usize],
    pub loop_branches: &'a [rustc_hir::HirId],
    pub resumes: &'a [(SourceArm, rustc_middle::mir::Location)],
    pub branch_rows: &'a BTreeMap<BranchId, (Option<usize>, Option<usize>)>,
    pub targets: &'a [(rustc_middle::mir::Location, usize, Vec<SourceArm>, Vec<SegmentPoint>)],
    pub arm_rows: &'a [(SourceArm, usize)],
    pub end_rows: &'a [(rustc_hir::HirId, usize)],
    pub nesting: &'a [(rustc_hir::HirId, usize)],
    pub returning_arms: &'a [SourceArm],
    pub regions: &'a [(rustc_hir::HirId, rustc_middle::mir::BasicBlock, rustc_middle::mir::Location)],
    pub dominates: &'a dyn Fn(rustc_middle::mir::BasicBlock, rustc_middle::mir::BasicBlock) -> bool,
    pub after_join: &'a dyn Fn(rustc_middle::mir::Location, rustc_middle::mir::Location) -> bool,
    pub dead_points: &'a [(usize, SegmentPoint)],
    pub exit_storage_ends: &'a [(SourceArm, Vec<Local>)],
    pub exit_paths: &'a BTreeMap<usize, SourceArm>,
    pub inherited_ends: &'a BTreeSet<(usize, String)>,
    pub arm_ends: &'a [(SourceArm, usize)],
    pub arm_jumps: &'a [(SourceArm, usize)],
    pub let_bindings: &'a LetBindings,
    pub reinit_fields: &'a BTreeSet<(usize, String)>,
    pub routes: &'a Routes,
    pub emptied: &'a (BTreeSet<rustc_middle::mir::Location>, BTreeSet<rustc_middle::mir::Location>),
}

impl PlaceInput<'_> {
    /// Whether this column is a temporary that the `while` test `branch`
    /// drops on both edges out of its switch (`Routes::operand_drops`).
    fn dropped_by_test(&self, branch: rustc_hir::HirId) -> bool {
        self.column.synthetic.is_some_and(|p| self.routes.operand_drops.contains(&(branch_key(branch), p.local)))
    }
}

/// The selected cells and row of a MIR sample for this column. A routed
/// copy of the sample may have a different leg, but never a different
/// sample point. Keep the full observations from this body's state table.
#[derive(Clone, Copy)]
struct SampleLayout<'a> {
    row: usize,
    input: Option<ObservedCell<'a>>,
    output: Option<ObservedCell<'a>>,
}

/// What `drawn_row` asks of a sample alone, whatever the place: worked out
/// once for the function, not for each of its columns.
#[derive(Debug)]
pub(super) struct SampleRows {
    /// The row that code behind a join, an arm's exit, a loop's pass and a
    /// pattern put it on, whichever is lowest.
    least: Vec<usize>,
    /// Per arm, the samples that enter it, and where from.
    entries: Vec<(SourceArm, Vec<(usize, rustc_middle::mir::Location)>)>,
    /// Per test, the lowest row its own sample is on.
    tests: BTreeMap<rustc_middle::mir::Location, usize>,
    /// Per loop arm that goes on after the loop, the last row of the loop,
    /// unless the arm's own code is above it.
    ends: Vec<(SourceArm, usize)>,
    /// Which of `ends` each sample is written above of, on that arm.
    ends_on: Vec<Vec<usize>>,
    /// Each sample's leg, for a place that outlives the loops around it.
    legs: Vec<Vec<SourceArm>>,
    /// The exits on whose paths a sample is. (`None`: on the way that goes on.)
    exits: BTreeMap<usize, Vec<Option<exits::ExitId>>>,
}
impl SampleRows {
    fn new(i: &PlaceInput<'_>) -> Self {
        let samples = i.samples;
        let head_of = |arm: &SourceArm| i.fork_rows.iter().find(|(b, _)| *b == arm.branch).map(|(_, r)| *r);
        let mut arm_exit_at: BTreeMap<rustc_middle::mir::Location, SourceArm> = BTreeMap::new();
        for s in samples { if let LegBoundary::ArmExit(arm) = s.boundary { if let Some(at) = point_locations(s.input).first() { arm_exit_at.entry(*at).or_insert(arm); } } }
        let least = samples.iter().map(|sample| {
            let after_target = point_locations(sample.output).first().copied().map_or(0, |at| i.targets.iter()
                .filter(|(to, _, _, _)| (i.after_join)(at, *to)).map(|(_, row, _, _)| *row)
                .chain(i.routes.late_joins.iter().filter(|(to, _)| (i.after_join)(at, *to)).map(|(_, row)| *row)).max().unwrap_or(0));
            let arm = match sample.boundary {
                LegBoundary::ArmExit(arm) => Some(arm),
                // (An arm that ends in a call leaves by the call's own
                // return edge. What the call does to the place is on the
                // call's row; only the edge is on the arm's last.)
                LegBoundary::Row(_) if sample.effect && crate::text_oracle::v2::enabled() => None,
                _ => point_locations(sample.input).first().and_then(|at| arm_exit_at.get(at)).copied(),
            };
            let arm_exit_row = arm.and_then(|arm| i.arm_ends.iter().find(|(a, _)| *a == arm)).map_or(0, |(_, end)| *end);
            let pass_end_row = if !matches!(sample.boundary, LegBoundary::Cleanup(_)) { 0 } else {
                sample.leg.iter().filter_map(|arm| i.routes.loop_body.get(&branch_key(arm.branch))
                    .filter(|(_, body)| *body == arm.index && head_of(arm).is_some_and(|head| sample.row <= head)).map(|(end, _)| *end))
                    .max().unwrap_or(0)
            };
            let pattern_row = point_locations(sample.output).first()
                .and_then(|at| i.let_bindings.pattern_rows.get(at)).copied().unwrap_or(0);
            after_target.max(arm_exit_row).max(pass_end_row).max(pattern_row)
        }).collect();
        let mut entries: Vec<(SourceArm, Vec<(usize, rustc_middle::mir::Location)>)> = Vec::new();
        let mut tests: BTreeMap<rustc_middle::mir::Location, usize> = BTreeMap::new();
        for (index, s) in samples.iter().enumerate() {
            match (s.boundary, s.output) {
                (LegBoundary::ArmEntry(arm), SegmentPoint::Edge { from, .. }) => match entries.iter_mut().find(|e| e.0 == arm) {
                    Some(e) => e.1.push((index, from)),
                    None => entries.push((arm, vec![(index, from)])),
                },
                (LegBoundary::Row(_), _) => if let Some(at) = point_locations(s.input).first() { let row = tests.entry(*at).or_insert(s.row); *row = (*row).max(s.row); },
                _ => {}
            }
        }
        let body_end = |arm: &SourceArm| samples.iter()
            .filter(|s| s.leg.iter().any(|a| a.branch == arm.branch && a != arm)).map(|s| s.row).max();
        let runs_inside = |arm: &SourceArm, end: usize| head_of(arm).is_some_and(|head| samples.iter()
            .any(|s| s.leg.contains(arm) && s.row > head && s.row < end));
        let ends: Vec<(SourceArm, usize)> = i.all_continuations.iter().filter(|arm| i.loop_branches.contains(&arm.branch))
            .filter_map(|arm| Some((*arm, body_end(arm)?))).filter(|(arm, end)| !runs_inside(arm, *end)).collect();
        let legs = samples.iter().enumerate().map(|(index, sample)|
            canonical_sample_leg(sample, index, i.all_continuations, i.resumes, i.exit_paths, i.nesting, i.after_join, &i.routes.in_arm)).collect();
        let mut exits: BTreeMap<usize, Vec<Option<exits::ExitId>>> = BTreeMap::new();
        for r in &i.routes.routed { exits.entry(r.sample).or_default().push(r.exit); }
        let ends_on = samples.iter().map(|s| ends.iter().enumerate()
            .filter(|(_, (arm, _))| s.leg.contains(arm) && head_of(arm).is_some_and(|head| s.row <= head)).map(|(n, _)| n).collect()).collect();
        SampleRows { least, entries, tests, ends, ends_on, legs, exits }
    }
}

/// Precomputed row-mapping helpers derived once from `PlaceInput` before
/// sample iteration.
struct PlaceCtx<'a> {
    input: &'a PlaceInput<'a>,
    place_ix: PlaceIx,
    layout: Vec<SampleLayout<'a>>,
    /// Which of `SampleRows::ends` this place keeps.
    ends: Vec<bool>,
    shared: &'a SampleRows,
    attempt_ends: Vec<(SourceArm, usize)>,
    /// geo9: the exits whose stub leaves the line with no arm to fork it
    /// from (`cells::branchless_departures`), each with its departure row
    /// and the leg it leaves; their own arm (`cells::exit_arm_key`) is the
    /// last arm of the legs of the samples only their path runs
    /// (`exit_arm_samples`).
    exit_arms: BTreeMap<exits::ExitId, (usize, Leg)>,
    exit_arm_samples: BTreeMap<usize, exits::ExitId>,
}

impl<'a> PlaceCtx<'a> {
    fn new(input: &'a PlaceInput<'a>, arena: &mut SiteArena) -> Self {
        let place_ix = arena.place(DrawPlace {
            locals: input.locals.iter().map(|l| l.as_usize()).collect(),
            synthetic: input.column.synthetic.cloned(),
            typed: input.column.places.to_vec(),
            label: input.name.to_owned(),
        });
        let samples = input.samples;
        let continuations = input.continuations;
        let routes = input.routes;
        let shared = routes.sample_rows.get_or_init(|| SampleRows::new(input));
        // (Not a temporary the test drops on both of its edges,
        // `Routes::operand_drops`: its samples in the test, including
        // the drop on the edge that leaves, stay on the test's row.)
        let ends: Vec<bool> = shared.ends.iter().map(|(arm, _)| continuations.contains(arm) && !input.dropped_by_test(arm.branch)).collect();

        let mut attempt_ends: Vec<(SourceArm, usize)> = Vec::new();
        for (&i, kept) in &routes.in_arm {
            for arm in kept.iter().filter(|a| !continuations.contains(a)) {
                match attempt_ends.iter_mut().find(|(a, _)| a == arm) {
                    Some((_, row)) => *row = (*row).max(samples[i].row),
                    None => attempt_ends.push((*arm, samples[i].row)),
                }
            }
        }
        let mut ctx = Self { input, place_ix, layout: Vec::new(), ends, shared, attempt_ends,
            exit_arms: BTreeMap::new(), exit_arm_samples: BTreeMap::new() };
        let cell = |at| input.table.row_plan_cell(input.function, input.column, at);
        ctx.layout = samples.iter().enumerate().map(|(index, sample)| {
            let input = cell(sample.input);
            let output = if sample.output == sample.input { input } else { cell(sample.output) };
            SampleLayout { row: ctx.drawn_row(index, input), input, output }
        }).collect();
        ctx
    }

    /// geo9: the leg a sample's observations are drawn on, `label`, with
    /// its exit's own arm where only that exit's path runs it
    /// (`exit_arm_samples`).
    fn with_exit_arm(&self, label: Leg, sample: Option<usize>) -> Leg {
        match sample.and_then(|s| self.exit_arm_samples.get(&s)) {
            Some(exit) => { let mut leg = label; leg.0.push((cells::exit_arm_key(*exit), 0)); leg }
            None => label,
        }
    }

    /// geo9: the leg of an exit's end (a terminal), `label`, with the
    /// exit's own arm where the exit is one of `exit_arms` and the end is on
    /// or past its departure row.
    fn with_exit_arm_of(&self, label: Leg, route: Option<&Route>, row: usize) -> Leg {
        let exit = route.and_then(|r| self.input.routes.exit_points.iter()
            .find(|e| r.kind == Some(e.kind) && r.written == Some(e.written) && self.exit_arms.get(&e.id).is_some_and(|(at, _)| *at <= row)));
        match exit {
            Some(e) => { let mut leg = label; leg.0.push((cells::exit_arm_key(e.id), 0)); leg }
            None => label,
        }
    }

    /// geo9: a sample only exits' paths run (their tails), drawn on a row
    /// above every such exit's departure (a `continue`'s back edge, whose
    /// span is its loop's test), where the place has no value on either
    /// side (the exit has ended it): no point of a line, which would have
    /// the exit's path hold nothing above where it leaves.
    fn above_its_exits(&self, index: usize, row: usize) -> bool {
        let i = self.input;
        if i.routes.exit_points.is_empty() { return false; }
        let SampleLayout { input, output, .. } = self.layout[index];
        if input.into_iter().chain(output).any(|c| Drawn::of(c.cell).has_value()) { return false; }
        let mut exits = self.shared.exits.get(&index).into_iter().flatten().copied().peekable();
        exits.peek().is_some() && exits.all(|e| e.is_some_and(|e| i.routes.exit_points.iter().any(|x| x.id == e && x.row > row)))
    }

    /// geo9: the exits of `exit_arms` for this place, from its cells
    /// without them: those a `Copy` value or a reference departs by only
    /// where the exit moves it (as `plan_branches` reads exit departures).
    fn find_exit_arms(&mut self, cells: &cells::PlaceCells) {
        let i = self.input;
        let never: BTreeSet<exits::ExitId> = i.routes.exit_points.iter()
            .filter(|e| e.departure.iter().all(|(_, to)| !i.routes.runs.contains(&to.block))).map(|e| e.id).collect();
        let mut found = cells::branchless_departures(cells, &never);
        if i.table.place_value_type(i.function, i.column.places).is_some_and(|t| t.copy || t.reference.is_some()) {
            let moves = |s: &usize| i.by_sample.get(s).into_iter().flatten().any(|(place, kind, _)| place == i.name && *kind == EffectKind::Move);
            found.retain(|exit, (row, _)| cells.cells.iter().any(|((p, r), c)| p.exit == Some(*exit) && r == row && c.samples.iter().any(moves)));
        }
        if found.is_empty() { return; }
        let normal: BTreeSet<usize> = i.routes.routed.iter().filter(|r| r.exit.is_none()).map(|r| r.sample).collect();
        let mut on: BTreeMap<usize, BTreeSet<exits::ExitId>> = BTreeMap::new();
        for r in &i.routes.routed { if let Some(e) = r.exit { on.entry(r.sample).or_default().insert(e); } }
        self.exit_arm_samples = on.into_iter().filter(|(s, es)| !normal.contains(s) && es.len() == 1)
            .filter_map(|(s, es)| es.into_iter().next().filter(|e| found.contains_key(e)).map(|e| (s, e))).collect();
        self.exit_arms = found;
    }

    fn pending(&self, at: rustc_middle::mir::Location) -> bool {
        !self.input.locals.is_empty() && self.input.locals.iter().all(|local|
            self.input.let_bindings.reads.contains_key(local) && !self.input.let_bindings.exists(*local, at))
    }

    fn staged(&self, at: rustc_middle::mir::Location, row: usize) -> Option<StagedBinding> {
        let mut all = self.input.locals.iter().map(|local| self.input.let_bindings.staged(*local, at, row));
        let first = all.next().flatten()?;
        all.all(|s| s == Some(first)).then_some(first)
    }

    fn head_of(&self, arm: &SourceArm) -> Option<usize> {
        self.input.fork_rows.iter().find(|(b, _)| *b == arm.branch).map(|(_, r)| *r)
    }

    fn fork_end(&self, index: usize) -> Option<usize> {
        let i = self.input;
        let LegBoundary::ArmEntry(arm) = i.samples[index].boundary else { return None };
        if i.routes.desugared_tests.contains(&branch_key(arm.branch))
            || canonical_sample_leg(&i.samples[index], index, i.continuations, i.resumes, i.exit_paths, i.nesting, i.after_join, &i.routes.in_arm).contains(&arm) { return None; }
        let mut kinds = i.by_sample.get(&index).into_iter().flatten()
            .filter(|(place, _, local)| place == i.name && local.is_none_or(|l| i.locals.contains(&l))).map(|(_, kind, _)| *kind).peekable();
        (kinds.peek().is_some() && kinds.all(|k| matches!(k, EffectKind::BorrowEnd | EffectKind::HoldEnd)))
            .then(|| self.head_of(&arm)).flatten()
    }

    /// The row of the last test that can fail into `arm`, below the row the
    /// condition starts on, if a borrow of the place ends on every way into
    /// that arm: by then it has ended on all of them.
    fn last_failure(&self, arm: SourceArm) -> Option<usize> {
        if !crate::text_oracle::v2::enabled() { return None; }
        let i = self.input;
        let entries = self.shared.entries.iter().find(|e| e.0 == arm).map_or(&[][..], |e| &e.1);
        let ends = |index: &usize| i.by_sample.get(index).into_iter().flatten().any(|(place, kind, _)| place == i.name && *kind == EffectKind::BorrowEnd);
        if entries.len() < 2 || !entries.iter().all(|(index, _)| ends(index)) { return None; }
        let test_row = |from: rustc_middle::mir::Location| self.shared.tests.get(&from).copied();
        entries.iter().filter_map(|&(_, from)| test_row(from)).max().filter(|row| self.head_of(&arm).is_some_and(|head| *row > head))
    }

    fn drawn_row(&self, index: usize, input: Option<ObservedCell<'_>>) -> usize {
        let i = self.input;
        let sample = &i.samples[index];
        let entry_row = match sample.boundary {
            LegBoundary::ArmEntry(arm) => self.last_failure(arm).unwrap_or_else(|| {
                let fork = self.head_of(&arm).filter(|fork| sample.row < *fork);
                i.arm_rows.iter().find(|(a, _)| *a == arm).map(|(_, r)| *r)
                    .filter(|r| *r <= sample.row || fork.is_some()).or(fork).unwrap_or(sample.row)
            }),
            _ => sample.row,
        };
        let attempt_row = self.attempt_ends.iter().filter(|(arm, _)| sample.leg.contains(arm)).map(|(_, row)| *row).max().unwrap_or(0);
        let exit_row = i.routes.exit_rows.get(&index).copied().filter(|_| !i.routes.exhaustion_samples.contains(&index)
            || input.is_some_and(|c| live_value(&Drawn::of(c.cell).permission())));
        exit_row.unwrap_or_else(|| self.shared.ends_on[index].iter().filter(|n| self.ends[**n])
            .map(|n| self.shared.ends[*n].1).fold(entry_row, usize::max).max(self.shared.least[index]).max(attempt_row))
    }

    fn completion(&self) -> Option<&'a BindingCompletion> {
        self.input.locals.first().and_then(|first| self.input.let_bindings.completions.get(first))
            .filter(|done| self.input.locals.iter().all(|l| self.input.let_bindings.completions.get(l).is_some_and(|d| d.reads == done.reads)))
    }
}

/// Mutable state threaded through the stages of `build_place`.
#[derive(Default)]
struct PlaceState {
    boundaries: Vec<ModelBoundary>,
    selections: BTreeMap<Selection, usize>,
    attachments: BTreeMap<Attachment, usize>,
    unexplained: Vec<usize>,
    borrow_receipts: Vec<(usize, rustc_middle::mir::Location)>,
    per_leg: BTreeMap<Leg, Vec<Observation>>,
    cell_after: BTreeMap<(Leg, usize), CellRef>,
    checked_loan_cells: BTreeMap<(Leg, usize), CellRef>,
    join_cells: BTreeMap<(Leg, usize), Vec<rustc_hir::HirId>>,
    cell_before: BTreeMap<(Leg, usize), SegmentPoint>,
    boundary_legs: Vec<Vec<rustc_hir::HirId>>,
    join_marks: Vec<(usize, Leg)>,
    reinit_legs: BTreeSet<Leg>,
    carried: BTreeMap<Leg, Vec<Carried>>,
    row_occurrences: BTreeMap<(Leg, usize), Vec<EffectOccurrence>>,
    loop_exits: Vec<(Leg, usize, Option<Permission>, Option<rustc_middle::mir::Location>, SiteId)>,
    join_sites: BTreeMap<BranchId, BTreeSet<SiteId>>,
    exit_sites: BTreeSet<SiteId>,
    after_loop_sites: BTreeSet<SiteId>,
    site_loans: BTreeMap<SiteId, BTreeSet<(usize, bool)>>,
    merge_sites: BTreeSet<SiteId>,
    merge_causes: BTreeMap<SiteId, EmptyCause>,
    dead_sites: BTreeSet<SiteId>,
    seam_tags: Vec<(Leg, usize, &'static str)>,
    loop_heads_at: Vec<(Leg, usize, LoopSpan)>,
    // Exact agreement of all incoming back edges, before joining
    // the initial entry. The leg and MIR head identify one loop.
    repeating: BTreeMap<(Leg, rustc_middle::mir::Location), Permission>,
    parents: Vec<(rustc_hir::HirId, Leg)>,
    branches: Vec<(rustc_hir::HirId, Vec<SourceArm>)>,
}

/// Output of stage 3 (`collect_branch_joins_and_forks`).
struct BranchForkInfo {
    tracked: bool,
    joins: Vec<Option<usize>>,
    arm_joins: Vec<Option<usize>>,
    forked_keys: BTreeSet<BranchId>,
    departures: BTreeSet<(BranchId, usize)>,
    own_join_cells: BTreeMap<BranchId, Permission>,
}

/// Output of stage 5 (`build_leg_intervals_and_terminals`).
struct LegIntervals {
    legs: BTreeMap<Leg, Vec<Interval<Permission>>>,
    holes: Vec<usize>,
    unobserved_rows: BTreeMap<Leg, Vec<(usize, usize)>>,
    live: BTreeMap<usize, LiveRow>,
    live_within: BTreeSet<usize>,
    lane_points: BTreeMap<Leg, Vec<Observation>>,
}

/// Output of stage 6 (`build_cells_and_plan_branches`).
struct BranchPlanOutput {
    cells: cells::PlaceCells,
    plan_branches: BTreeMap<BranchId, PlaceBranch>,
    cover: Vec<CoverSpan>,
    arm_real: BTreeMap<(BranchId, usize), rustc_hir::HirId>,
}

/// Stage 1 of `BodyModel::place`: sorts MIR samples by `drawn_row` and MIR RPO
/// order, records per-leg observations, arrival sites, boundaries, attachments,
/// borrow receipts, and per-site active loans into `st`.
fn collect_sample_observations(p: &PlaceCtx<'_>, st: &mut PlaceState, arena: &mut SiteArena) {
    let i = p.input;
    let (name, locals, samples, by_sample, ctx, fork_rows, table, function, continuations, rpo, resumes, end_rows, nesting, regions, dominates, after_join, dead_points, exit_paths, inherited_ends, reinit_fields, routes) = (
        i.name, i.locals, i.samples, i.by_sample, i.ctx, i.fork_rows, i.table, i.function, i.continuations, i.rpo, i.resumes, i.end_rows, i.nesting, i.regions, i.dominates, i.after_join, i.dead_points, i.exit_paths, i.inherited_ends, i.reinit_fields, i.routes,
    );
    let place_ix = p.place_ix;
    let PlaceState {
        boundaries, selections, attachments, unexplained, borrow_receipts, per_leg,
        cell_after, checked_loan_cells, cell_before, boundary_legs, reinit_legs,
        carried, row_occurrences, loop_exits, join_sites, exit_sites, after_loop_sites,
        site_loans, seam_tags, parents, branches, ..
    } = st;
    let mut order: Vec<usize> = (0..samples.len()).collect();
    order.sort_by_cached_key(|&i| {
        let at = point_locations(samples[i].output).first().copied();
        (p.layout[i].row, at.map_or(usize::MAX, |l| rpo.get(l.block.index()).copied().unwrap_or(usize::MAX)),
            at.map_or(0, |l| l.statement_index), i)
    });
    // (mf7: the stroke content each leg last observed, `content_changed`.)
    let mut last_content: BTreeMap<Leg, (Option<Vec<String>>, Option<bool>)> = BTreeMap::new();
    // (home1: what the arms of each branch hand back to the leg the
    // branch left, by that leg and branch: the content the leg goes on
    // with after the join, or `None` where the arms disagree. Without it
    // the leg's last observation is the one before the branch, and a
    // statement past the join with no input cell (1909's tp at L7, whose
    // arms each moved tp.0) reads as a content change.)
    let mut joined: BTreeMap<(Leg, BranchId), Option<(Option<Vec<String>>, Option<bool>)>> = BTreeMap::new();
    let mut noted: Vec<SourceArm> = Vec::new();
    for index in order {
        let sample = &samples[index];
        let SampleLayout { row, input, output } = p.layout[index];
        if p.above_its_exits(index, row) { continue; }
        // The leg as the place's timeline sees it: a loop's arm that
        // continues after it is its parent leg's continuation.
        let mut sample_leg = if continuations.len() == i.all_continuations.len() { p.shared.legs[index].clone() }
            else { canonical_sample_leg(sample, index, continuations, resumes, exit_paths, nesting, after_join, &routes.in_arm) };
        let effects: BTreeSet<EffectKind> = by_sample.get(&index).into_iter().flatten()
            .filter(|(place, _, local)| place == name && local.is_none_or(|l| locals.contains(&l)))
            .map(|(_, kind, _)| *kind).collect();
        // A guard's loan runs on the attempted arm. Another arm of
        // the same match may be present as an exit test. Preserve that
        // test on the route, but let the attempt select the loan's lane.
        if sample_leg.len() > 1 && (effects.contains(&EffectKind::Borrow) || effects.contains(&EffectKind::BorrowEnd)) {
            let attempt = routes.in_arm.get(&index);
            if let Some(pos) = sample_leg.windows(2).position(|pair| pair[0].branch == pair[1].branch
                && attempt.is_some_and(|arms| arms.contains(&pair[1]))) {
                sample_leg.swap(pos, pos + 1);
            }
        }

        // (Most samples are on the leg of the one before.)
        let known = noted == sample_leg;
        if !known { noted.clone_from(&sample_leg); }
        for (depth, arm) in sample_leg.iter().enumerate().filter(|_| !known) {
            let parent = leg_label(&sample_leg[..depth]);
            if !parents.iter().any(|(b, p)| *b == arm.branch && *p == parent) { parents.push((arm.branch, parent)); }
            let at = branches.iter().position(|(b, _)| *b == arm.branch).unwrap_or_else(|| {
                branches.push((arm.branch, Vec::new()));
                branches.len() - 1
            });
            let arms = &mut branches[at].1;
            if !arms.contains(arm) { arms.push(*arm); }
        }
        // (A sample in code that never runs, reached only by borrowck's
        // imaginary edges, with no cell for the place on either side:
        // nothing runs there for the place's line to stop at, and no
        // state to show. It observes nothing: no hole.)
        if input.is_none() && output.is_none()
            && !point_locations(sample.input).iter().chain(point_locations(sample.output).iter()).all(|l| routes.runs.contains(&l.block)) { continue; }
        let label = p.with_exit_arm(leg_label(&sample_leg), Some(index));
        // (A point that only looks at the place, written on this row but
        // run before the leg's points on the rows above: the storage of a
        // tail expression's temporary, allocated where the body starts.
        // Where the place's state there is not the one the rows above
        // leave, it is an older one, not the state the row begins in.
        // In a loop those rows can also run before it, one pass earlier.)
        let looks_only = !sample.effect && effects.is_empty() && sample.input == sample.output;
        if looks_only && crate::text_oracle::v2::enabled() && point_locations(sample.output).first().is_some_and(|&at| per_leg.get(&label)
            .and_then(|points| points[..points.partition_point(|o| o.row < row)].last())
            .is_some_and(|o| o.state != output.map(|o| Drawn::of(o.cell).permission())
                && !routes.loops.iter().any(|l| l.goes_round && l.head <= o.row && row <= l.end)
                && o.at.is_some_and(|above| if at.block == above.block { at.statement_index < above.statement_index } else { dominates(at.block, above.block) }))) { continue; }
        // Task A: the sample's input and output are sites of their own
        // (whatever their permissions), joined by the instruction.
        let route = arena.route_of(index, &sample.leg, &label);
        let edge_only = sample.input == sample.output && matches!(sample.input, SegmentPoint::Edge { .. });
        let in_site = arena.site(place_ix, SiteOrigin::Mir { sample: index, point: sample.input, phase: if edge_only { Phase::Edge } else { Phase::Input } },
            route, row, input.is_some().then_some(CellRef::Point(sample.input)), input.is_some().then_some(CellRef::Point(sample.input)), Vec::new());
        let out_site = if edge_only { in_site } else {
            arena.site(place_ix, SiteOrigin::Mir { sample: index, point: sample.output, phase: Phase::Output },
                route, row, output.is_some().then_some(CellRef::Point(sample.output)), output.is_some().then_some(CellRef::Point(sample.output)), Vec::new())
        };
        if matches!(sample.boundary, LegBoundary::ArmExit(_)) && !sample.effect {
            arena.exit_inputs.insert(out_site, in_site);
        }
        let (drawn_in, drawn_out) = (input.map(|i| Drawn::of(i.cell)), output.map(|o| Drawn::of(o.cell)));
        let (before, mut after) = (drawn_in.as_ref().map(Drawn::permission), drawn_out.as_ref().map(Drawn::permission));
        // (Until something acts on the field again: the table's later
        // cells keep the stale state too.)
        let acts_here = by_sample.get(&index).into_iter().flatten().any(|(place, kind, _)| place == name && *kind != EffectKind::Init);
        if acts_here || after.as_ref().is_some_and(Permission::has_value) { reinit_legs.remove(&label); }
        let was_active = reinit_legs.contains(&label);
        if reinit_fields.contains(&(index, name.to_owned())) { reinit_legs.insert(label.clone()); }
        let stale = |state: &mut Permission| if matches!(state.init, Init::Moved | Init::Maybe | Init::Partly) { state.init = Init::Own; state.partial = false; };
        let mut before = before;
        if was_active { if let Some(b) = before.as_mut() { stale(b); } }
        if reinit_legs.contains(&label) { if let Some(a) = after.as_mut() { stale(a); } }
        // (Dropping parent-leg samples inside a branch's MIR region was
        // tried: more false strokes, see the report.)
        let _ = (regions, dominates);
        // No-MIR rows (the neighbour rule): nothing runs on this leg
        // between its previous point and this row, so the line arrives
        // here in the state it had (the sample's input). An arm's first
        // point arrives from its fork row in the state it entered with.
        // (Only where no deeper leg runs in between: rows a nested
        // branch's arms run aren't this leg's to carry.)

        let nested_between = |from: usize, to: usize| { crate::work::work(crate::work::Work::Legs, per_leg.len()); per_leg.iter()
            .any(|(l, ps)| (label.is_empty() && !l.is_empty() || l != &label && l.starts_with(&label))
                // (The samples come by their rows.)
                && ps.get(ps.partition_point(|o| o.row <= from)).is_some_and(|o| o.row < to)) };
        let nested_fork = |from: usize| nested_between(from, row);
        // (Asked only where the answer counts: all other legs are looked at.)
        let last = per_leg.get(&label).and_then(|ps| ps.last());
        let nested_effect = last.is_some_and(|o| o.row < row && o.state.is_some() && o.state == before && before != after && nested_between(o.row, row));
        let begins = last.is_none() && before.as_ref().is_some_and(Permission::has_value);
        {
            let at_in = point_locations(sample.input).first().copied();
            // (And only when the leg it left had that state at the fork
            // and kept it to this row: a borrow between the fork row and
            // the arm's first sample is the parent's, `v.first()` before
            // a `let … else`.)
            let parent = leg_label(&sample_leg[..sample_leg.len().saturating_sub(1)]);
            let parent_keeps = |fork: usize| per_leg.get(&parent).is_some_and(|ps| {
                ps.iter().filter(|o| o.row <= fork).last().is_some_and(|o| o.state == before)
                    && ps.iter().filter(|o| o.row > fork && o.row <= row).all(|o| o.state == before)
            });
            let fork_ok = sample_leg.last().filter(|_| begins).and_then(|arm| fork_rows.iter().find(|(b, _)| *b == arm.branch)).map(|(_, f)| *f)
                .filter(|fork| !nested_fork(*fork) && parent_keeps(*fork));
            // (Task B: a guarded arm's attempt, `Routes::in_arm`, starts
            // where the path that leads there is: the leg it leaves holds
            // the attempt's input up to its first point, the entry edge.)
            if routes.in_arm.get(&index).is_some_and(|kept| kept.iter().any(|a| !continuations.contains(a)))
                && per_leg.get(&label).is_none_or(|p| p.is_empty()) && input.is_some() {
                let parent_leg = canonical_sample_leg(sample, index, continuations, resumes, exit_paths, nesting, after_join, &BTreeMap::new());
                let parent_label = leg_label(&parent_leg);
                if parent_label != label {
                    let parent_route = arena.route(parent_leg.iter().map(arm_id).collect(), &parent_label);
                    let site = arena.derived(place_ix, "attempt_entry", Some(in_site), parent_route, row);
                    per_leg.entry(parent_label.clone()).or_default().push(Observation { row, state: before.clone(), at: at_in, site });
                    cell_after.entry((parent_label, row)).or_insert(CellRef::Point(sample.input));
                }
            }
            let points = per_leg.entry(label.clone()).or_default();
            // (The leg's previous observation runs into this sample's
            // input: the compiler proves it where both observe one point.)
            if let Some(prev) = points.last() {
                let proven = arena.point(prev.site).is_some_and(|p| p == sample.input);
                arena.edge(prev.site, in_site, FlowRole::Sequence, proven);
            }
            let arrival = match points.last().map(|o| (&o.row, &o.state)) {
                Some((r, state)) if *r < row && state.is_some() && *state == before && before != after && !nested_effect => Some(vec![row]),
                // An arm's first point arrives from its fork row in the
                // state it was entered with (the arm's entry edge, the
                // state the renderer reads before the arm's first mark).
                None => fork_ok.filter(|fork| *fork < row && before.as_ref().is_some_and(Permission::has_value))
                    .map(|fork| vec![fork, row]),
                _ => None,
            };
            let from = points.last().map(|o| o.row);
            let first = points.is_empty();
            // (An arm entered by its switch edge, `ArmEntry`, is lent as
            // the edge leaves it from the fork on: a loan the edge ends,
            // the `None` arm's, restricts nothing on the whole arm, D2.
            // A holder whose own use ends there keeps its line to its
            // end's mark.)
            let arm_output = first && matches!(sample.boundary, LegBoundary::ArmEntry(_)) && after.as_ref().is_some_and(Permission::has_value)
                && after.as_ref().map(|p| p.reference_live) == before.as_ref().map(|p| p.reference_live);
            let entered = if arm_output {
                after.clone()
            } else { before.clone() };
            for r in arrival.into_iter().flatten() {
                // (The input cell carried to the arrival row: a derived
                // site of the input, not an observation of its own.)
                let site = arena.derived(place_ix, "arrival", Some(in_site), route, r);
                // The geometry copies the input. Its displayed cell on
                // an entered arm can instead belong to the outgoing edge.
                if arm_output { arena.arrivals.insert(site, out_site); }
                points.push(Observation { row: r, state: entered.clone(), at: at_in, site });
                if input.is_some() {
                    cell_after.entry((label.clone(), r)).or_insert(CellRef::Point(sample.input));
                }
                carried.entry(label.clone()).or_default().push(Carried { row: r, from: from.unwrap_or(row), at: at_in,
                    to: if first { "arm entry" } else { "effect" } });
            }
        }
        if input.is_some() {
            cell_before.entry((label.clone(), row)).or_insert(sample.input);
        }
        if output.is_some() {
            cell_after.insert((label.clone(), row), CellRef::Point(sample.output));
        }
        // S2: before its `let` finishes the binding doesn't exist (E0425
        // inside its own initializer): what MIR stores in its slot is the
        // initializer's value, which no stroke of the binding draws. (A
        // branch's arms keep their lanes, D1's staging: they lead to the
        // join, where the binding gets the selected value.)
        // (A row that never runs keeps the checked path's line, whose
        // note says so: `stroke_title` states the staged value there.)
        let staging = point_locations(sample.output).first().and_then(|&at| p.staged(at, row));
        let dead_row = dead_points.iter().any(|(r, _)| *r == row);
        let shown = if staging.is_some_and(|s| s.init != LetInit::Branch) && !dead_row { None } else { after.clone() };
        if let Some(cell) = output.as_ref().map(|o| match o.cell { Ok(c) => &c.lent, Err(c) => &c.lent }) {
            let loans: BTreeSet<(usize, bool)> = cell.iter().map(|l| (l.loan, table.loan(function, l.loan).is_none_or(|info| info.runs))).collect();
            if loans.iter().any(|(_, runs)| !runs) {
                checked_loan_cells.entry((label.clone(), row)).or_insert(CellRef::Point(sample.output));
            }
            site_loans.insert(out_site, loans);
        }
        per_leg.entry(label.clone()).or_default().push(Observation { row, state: shown.clone(), at: point_locations(sample.output).first().copied(), site: out_site });
        if routes.after_loop.contains(&index) { after_loop_sites.insert(out_site); }
        // (Task B: a loop arm that goes on after the loop is that path's
        // own arm on its code, `Routes::in_arm`, and the same path is the
        // leg it goes on as: the leg's line runs through the arm's exit
        // to the code after the loop. The point is one MIR point on both,
        // a derived site of the arm's.)
        // (Not the edge into the arm: the other arms leave the leg there too.)
        let enters = crate::text_oracle::v2::enabled() && matches!(sample.boundary, LegBoundary::ArmEntry(_));
        if !enters && routes.in_arm.get(&index).is_some_and(|kept| kept.iter().any(|a| continuations.contains(a))) {
            let goes_on = canonical_sample_leg(sample, index, continuations, resumes, exit_paths, nesting, after_join, &BTreeMap::new());
            let goes_on_label = leg_label(&goes_on);
            if goes_on_label != label {
                let goes_on_route = arena.route(goes_on.iter().map(arm_id).collect(), &goes_on_label);
                let site = arena.derived(place_ix, "goes_on", Some(out_site), goes_on_route, row);
                exit_sites.insert(site);
                let points = per_leg.entry(goes_on_label.clone()).or_default();
                if let Some(prev) = points.last() { arena.edge(prev.site, site, FlowRole::Sequence, false); }
                points.push(Observation { row, state: shown, at: point_locations(sample.output).first().copied(), site });
                if output.is_some() { cell_after.insert((goes_on_label, row), CellRef::Point(sample.output)); }
            }
        }
        // A branch whose other arms leave: the arm that goes on hands its
        // exit state to the leg the branch left (its only join).
        if let LegBoundary::ArmExit(arm) = sample.boundary {
            if let Some((_, to)) = resumes.iter().find(|(r, _)| *r == arm) {
                if let Some(depth) = sample_leg.iter().position(|a| *a == arm) {
                    // (Where the branch expression ends, when a leaving
                    // arm's rows come after the resumed one's: the leg
                    // the branch left goes on after them.)
                    let row = end_rows.iter().find(|(b, _)| *b == arm.branch).map_or(row, |(_, end)| row.max(*end));
                    let parent = leg_label(&sample_leg[..depth]);
                    let route = arena.route(sample_leg[..depth].iter().map(arm_id).collect(), &parent);
                    let site = arena.derived(place_ix, "resumed", Some(out_site), route, row);
                    join_sites.entry(branch_key(arm.branch)).or_default().insert(site);
                    loop_exits.push((parent, row, after.clone(), Some(*to), site));
                    seam_tags.push((leg_label(&sample_leg[..depth]), row, "resumed"));
                }
            }
        }
        let key_changed = match (input, output) {
            (Some(a), Some(b)) => DrawKey::of(a.cell) != DrawKey::of(b.cell),
            (None, None) => false,
            _ => true,
        };
        // (mf7: a statement that changes what the place's stroke states
        // with its permission unchanged, another part moved out of a
        // partly moved place, a ManuallyDrop's contents taken or written
        // again: the stroke must not run on over the change.)
        let content = |cell: crate::facts::table::RowCell<'_>| match cell {
            Ok(c) => (c.parts.as_ref().map(|p| p.moved.clone()), c.manually_taken.as_ref().map(|t| t.maybe)),
            Err(_) => (None, None),
        };
        // (Where the table has no cell before the statement, the leg's
        // last observed one: a write through a raw pointer, `ptr::write`.)
        let previous = match input {
            Some(a) => Drawn::of(a.cell).has_value().then(|| content(a.cell)),
            None => last_content.get(&label).cloned(),
        };
        let content_changed = sample.effect && output.is_some_and(|b| Drawn::of(b.cell).has_value()
            && previous.as_ref().is_some_and(|p| *p != content(b.cell)));
        match output {
            Some(b) if Drawn::of(b.cell).has_value() => { last_content.insert(label.clone(), content(b.cell)); }
            Some(_) => { last_content.remove(&label); }
            None => {}
        }
        if let (LegBoundary::ArmExit(arm), Some(b)) = (sample.boundary, output) {
            if let Some(depth) = sample_leg.iter().position(|a| *a == arm) {
                let parent = leg_label(&sample_leg[..depth]);
                let here = Drawn::of(b.cell).has_value().then(|| content(b.cell));
                let merged = joined.entry((parent.clone(), branch_key(arm.branch))).or_insert_with(|| here.clone());
                if *merged != here { *merged = None; }
                match merged {
                    Some(c) => { last_content.insert(parent, c.clone()); }
                    None => { last_content.remove(&parent); }
                }
            }
        }
        let mut occurrences: Vec<(usize, EffectOccurrence)> = ctx.sample_ids.get(&index).into_iter().flatten()
            .filter(|(place, local, _)| place == name && local.is_none_or(|l| locals.contains(&l)))
            .map(|&(_, _, id)| (id, EffectOccurrence { id: ctx.ids[id].0.clone(), ix: EffectIx(id as u32), edge: ctx.ids[id].1, raw_leg: leg_label(&sample.leg),
                before: Some(CellRef::Point(sample.input)), after: Some(CellRef::Point(sample.output)) }))
            .collect();
        occurrences.sort_by_key(|(id, _)| (ctx.ids[*id].2, *id));
        occurrences.dedup_by_key(|(id, _)| *id);
        let occurrences: Vec<EffectOccurrence> = occurrences.into_iter().map(|(_, o)| o).collect();
        // Task A: each effect at the sample is a site between its input
        // and output, in MIR order.
        let mut sample_sites = vec![in_site];
        for o in &occurrences {
            let site = arena.site(place_ix, SiteOrigin::Effect { sample: index, effect: o.ix }, route, row, o.before, o.after, vec![o.ix]);
            sample_sites.push(site);
        }
        if out_site != in_site { sample_sites.push(out_site); }
        for pair in sample_sites.windows(2) { arena.edge(pair[0], pair[1], FlowRole::Within, true); }
        row_occurrences.entry((label.clone(), row)).or_default().extend(occurrences.iter().cloned());
        // A changed sample with no fact attached to it on this place:
        // the attachment rules look for the fact that explains it.
        // (A loan of part of a reference's referent starting or ending
        // changes what the stroke states, not its style, #1073.)
        let part_loans = |d: &Drawn| -> Vec<usize> { d.lent.iter().filter(|(_, kind)| kind.starts_with("part")).map(|(loan, _)| *loan).collect() };
        let attachment = match (&drawn_in, &drawn_out) {
            (Some(a), Some(b)) if effects.is_empty() && (before != after || content_changed || part_loans(a) != part_loans(b)) => {
                let locations: BTreeSet<_> = point_locations(sample.input).into_iter()
                    .chain(point_locations(sample.output)).collect();
                let records = locations.iter().flat_map(|at| ctx.by_location.get(at).into_iter().flatten())
                    .map(|&i| &ctx.records[i]);
                let receipt = locations.iter().any(|at| ctx.writes.get(at).is_some_and(|w| !w.is_disjoint(locals)));
                attach_rule(name, a, b, records, receipt)
            }
            _ => None,
        };
        if let Some(rule) = attachment { *attachments.entry(rule).or_insert(0) += 1; }
        // The place starts holding a loan here: it receives a borrow,
        // whether it is a reference or a value that carries one.
        if let Some(after_cell) = &drawn_out {
            let held_before: BTreeSet<usize> = drawn_in.iter().flat_map(|d| d.holds.iter().copied()).collect();
            if after_cell.holds.iter().any(|loan| !held_before.contains(loan))
                && !borrow_receipts.iter().any(|(r, _)| *r == row)
            {
                if let Some(&at) = point_locations(sample.output).first() { borrow_receipts.push((row, at)); }
            }
        }
        // A storage end of an empty slot is no effect a student sees
        // (EmptyStorage); any other fact is.
        let effects = if inherited_ends.contains(&(index, name.to_owned())) {
            // (A move inherited from the parent only on a field the
            // drawing shows, one with a dot of its own: otherwise its
            // column has no line for the move to end.)
            let shown = boundaries.iter().any(|b: &ModelBoundary| b.selection.is_dot() && !b.effects.is_empty());
            inherited_end(effects, before.as_ref().map(Permission::has_value)).into_iter()
                .filter(|k| *k != EffectKind::Move || shown).collect()
        } else { effects };
        let holds_value = before.as_ref().is_some_and(Permission::has_value) || after.as_ref().is_some_and(Permission::has_value);
        let direct = effects.iter().any(|k| *k != EffectKind::StorageDead) || !effects.is_empty() && holds_value;
        let mut selection = select(before.as_ref(), after.as_ref(), direct || attachment.is_some(), sample.effect, key_changed);
        if content_changed && matches!(selection, Selection::SamePermission | Selection::Unchanged | Selection::Lifetime) { selection = Selection::Unexplained; }
        if debug().model_dump.as_deref().is_some_and(|v| v.strip_suffix('*') == Some(&name[..])) {
            eprintln!("DUMPALL {name} #{index} row {row} (sample row {}) leg [{label}] {:?} in {:?} out {:?} {:?}->{:?} {:?} content {:?} -> {:?} effect {}", sample.row,
                sample.boundary, sample.input, sample.output, before.as_ref().map(|p| p.init), after.as_ref().map(|p| p.init), effects,
                input.map(|a| content(a.cell)), output.map(|b| content(b.cell)), sample.effect);
        }
        if debug().model_dump.as_deref().is_some_and(|v| v == &name[..]) && (key_changed || !effects.is_empty()) {
            eprintln!("DUMP {name} row {row} (sample row {}) leg [{label}] {:?} in {:?} out {:?} {:?} {:?}", sample.row,
                sample.boundary, sample.input, sample.output, effects, selection);
        }
        if selection == Selection::Effect && !effects.is_empty()
            && effects.iter().all(|k| matches!(k, EffectKind::BorrowEnd | EffectKind::HoldEnd))
            // (Or a place with no cell on either side: its storage has
            // ended, it has no line to put the dot on.)
            && (before.as_ref().is_some_and(|b| before == after && !live_value(b)) || before.is_none() && after.is_none())
        {
            selection = Selection::DeadHolderRelease;
        }
        *selections.entry(selection).or_insert(0) += 1;
        if selection == Selection::Unexplained { unexplained.push(row); }
        if selection.is_dot() {
            // A liveness-only change doesn't split the place's own
            // timeline at a branch (it ends a reference's use, D9).
            // (A loan of part of a reference's referent starting or
            // ending is a change too, though not of its style, #1073.)
            let parts = |d: &Option<Drawn>| -> Vec<usize> { d.iter().flat_map(|d| d.lent.iter())
                .filter(|(_, kind)| kind.starts_with("part")).map(|(loan, _)| *loan).collect() };
            let liveness_only = matches!((&before, &after), (Some(a), Some(b))
                if Permission { reference_live: None, ..a.clone() } == Permission { reference_live: None, ..b.clone() })
                && parts(&drawn_in) == parts(&drawn_out);
            if !liveness_only { boundary_legs.push(sample_leg.iter().map(|arm| arm.branch).collect()); }
            let at = point_locations(sample.output).first().copied();
            let drops = ctx.drops.get(&index).into_iter().flatten()
                .filter(|(path, local, _)| path == name && local.is_some_and(|l| locals.contains(&l)))
                .map(|(_, _, drop)| drop.clone()).collect();
            let reassigned_value = ctx.reassignments.get(&index).is_some_and(|places| places.contains(name));
            let assigned_part = ctx.part_assignments.get(&index).and_then(|parts| parts.get(name)).cloned()
                .filter(|part| part != name);
            // (A storage end where the binding doesn't exist, on the way
            // out of its own initializer, ends nothing it has.)
            let unbound = !effects.is_empty() && effects.iter().all(|e| matches!(e, EffectKind::StorageDead | EffectKind::ScopeEnd))
                && at.is_some_and(|at| p.pending(at));
            // (The loans the facts at this occurrence issue or end on the place.)
            let loans: BTreeSet<usize> = point_locations(sample.output).iter().flat_map(|l| ctx.by_location.get(l).into_iter().flatten())
                .map(|&i| &ctx.records[i]).filter(|r| r.places.iter().any(|p| p == name)).filter_map(|r| r.loan).collect();
            let staged = staging.filter(|_| effects.iter().any(|e| matches!(e, EffectKind::Init | EffectKind::Borrow | EffectKind::Copy | EffectKind::Move)));
            // (Where the mark would be drawn below the fork: a one-row
            // arm's is on the fork's row already.)
            boundaries.push(ModelBoundary { sample: Some(index), row: p.fork_end(index).filter(|fork| *fork < row).unwrap_or(row), leg: label, assigned_part, unbound, staged, drops, reassigned_value, changed: key_changed, selection, attachment, at, effects, occurrences,
                structure: structure(sample.boundary), point: Some(sample.output), loans, sites: sample_sites, ..Default::default() });
        }
    }

}

/// Stage 2 of `BodyModel::place`: adds `extra` structural boundaries and
/// processes `terminals` (function exits, outliving exits into `passing`,
/// exit arrivals, and `never_returns` markers), returning `passing`.
fn apply_extras_and_terminals(p: &PlaceCtx<'_>, st: &mut PlaceState, arena: &mut SiteArena) -> Vec<(Leg, usize, Route)> {
    let i = p.input;
    let (name, column, locals, extra, terminals, table, function, continuations, resumes, nesting, after_join, routes) = (
        i.name, i.column, i.locals, i.extra, i.terminals, i.table, i.function, i.continuations, i.resumes, i.nesting, i.after_join, i.routes,
    );
    let place_ix = p.place_ix;
    let PlaceState {
        boundaries, per_leg, cell_after, cell_before, carried, ..
    } = st;
    for &(row, effect, structure, effect_ix) in extra {
        // (A parameter's end where the function returns.)
        let route = (structure == "fn_exit").then(|| Route { kind: None, site: None, row, written: None, leaves_fn: true, leaves: Vec::new(), outlived: false });
        let trunk = arena.route(Vec::new(), &Leg::default());
        let site = arena.site(place_ix, SiteOrigin::Structural { what: structure, effect: effect_ix }, trunk, row, None, None, effect_ix.into_iter().collect());
        boundaries.push(ModelBoundary { row, effects: BTreeSet::from([effect]), structure, route, sites: vec![site], ..Default::default() });
    }
    // Exits the place outlives (a `break` out of a loop it was declared
    // before): their leg, row and route.
    let mut passing: Vec<(Leg, usize, Route)> = Vec::new();
    // A function exit ends every place that still has a cell there.
    if debug().model_dump.as_deref().is_some_and(|v| v.strip_suffix('*') == Some(&name[..])) {
        for (row, leg, point) in terminals {
            eprintln!("DUMPALL {name} terminal row {row} leg [{}] {point:?} cell {}", leg_label(leg), table.row_plan_cell(function, column, *point).is_some());
        }
    }
    for (terminal, (row, leg, point)) in terminals.iter().enumerate() {
        // (A `break` or `continue` out of a scope the place outlives.)
        let outlives = routes.terminal_targets.get(terminal).copied().flatten()
            .is_some_and(|target| !locals.iter().any(|l| routes.decl_spans.get(l).is_some_and(|d| target.contains(*d))));
        let unbound = point_locations(*point).first().is_some_and(|&at| p.pending(at));
        if let Some(cell) = table.row_plan_cell(function, column, *point) {
            let at = point_locations(*point).first().copied();
            // A panic ends its execution path, not the lexical
            // scope of an already-moved binding or the storage of a
            // temporary that ended earlier. Their remaining state cells
            // carry borrowck history, not a value for this call to drop.
            // Pending bindings still need their diverging-initializer
            // path, and non-panic exits keep their own teaching notes.
            if !unbound && !Drawn::of(cell.cell).has_value()
                && at.is_some_and(|at| routes.diverging.iter().any(|d| d.2 == at && d.3))
            {
                continue;
            }
            let mut leg: Vec<SourceArm> = leg.iter().copied().filter(|arm| !continuations.contains(arm)
                && !resumes.iter().any(|(r, to)| r == arm && at.is_some_and(|l| after_join(l, *to)))).collect();
            // (The samples' canonical order.)
            {
                leg.sort_by_key(|arm| (nesting.iter().find(|(b, _)| *b == arm.branch).map_or(usize::MAX, |(_, d)| *d),
                    arm.branch.local_id.as_usize(), arm.index));
            }
            // (geo9: an exit's end, on its own arm, `PlaceCtx::exit_arms`.)
            let label = p.with_exit_arm_of(leg_label(&leg), routes.terminal_route(terminal, *row).as_ref(), *row);
            // (The place goes on past the exit: no end of its line here,
            // but its arm's path still leaves there, `PlaceArm::leaves`.)
            if outlives {
                if let Some(route) = routes.terminal_route(terminal, *row) { passing.push((label.clone(), *row, route)); }
                continue;
            }
            // (In row order: a path that leaves early, a `break 'outer`,
            // reaches its exit on an earlier row than the leg's last.)
            let route = arena.route(leg.iter().map(arm_id).collect(), &label.clone());
            let site = arena.site(place_ix, SiteOrigin::Terminal { terminal, point: *point }, route, *row,
                Some(CellRef::Point(*point)), Some(CellRef::Point(*point)), Vec::new());
            let points = per_leg.entry(label.clone()).or_default();
            let at = points.iter().position(|o| o.row > *row).unwrap_or(points.len());
            let exit_state = Some(Drawn::of(cell.cell).permission());
            // (The neighbour rule at the exit: the line arrives on the
            // exit row in the state it last had, then ends there; an
            // unused reference parameter's line reaches its scope end.)
            let arrival = at.checked_sub(1).and_then(|i| points.get(i)).filter(|o| o.row < *row && o.state.is_some() && o.state != exit_state)
                .map(|o| (o.state.clone(), o.site));
            let exit_at = point_locations(*point).first().copied();
            if let Some((state, previous)) = arrival {
                // (The previous observation carried to the exit row.)
                let carried_site = arena.derived(place_ix, "exit_arrival", Some(previous), route, *row);
                points.insert(at, Observation { row: *row, state, at: exit_at, site: carried_site });
                carried.entry(label.clone()).or_default().push(Carried { row: *row, from: points[at.saturating_sub(1)].row, at: None, to: "exit" });
                points.insert(at + 1, Observation { row: *row, state: exit_state, at: exit_at, site });
            } else {
                points.insert(at, Observation { row: *row, state: exit_state, at: exit_at, site });
            }
            cell_before.entry((label.clone(), *row)).or_insert(*point);
            cell_after.entry((label.clone(), *row)).or_insert(CellRef::Point(*point));
            let route = routes.terminal_route(terminal, *row);
            // (A call of a local closure that never returns ends the
            // path as any call that never returns does, but MIR goes on
            // past it: the place's scope doesn't end here; its mark says
            // why its line does, `never_returns`.)
            // (rgap2, D29: so does a `-> !` call's path the place departs
            // by, `Routes::never_departures`: its mark says what happens
            // to the place there, not that its scope ends.)
            let (call, never_returns) = exit_at.and_then(|at| routes.diverging.iter().find(|d| d.2 == at && (!leg.is_empty() && Drawn::of(cell.cell).has_value() && locals.iter().any(|&l| routes.never_departures.contains(&(at, l))))))
                .map_or((None, None), |(_, call, at, panics)| (Some(call.clone()), Some((*at, *panics))));
            boundaries.push(ModelBoundary { unbound, row: *row, leg: label.clone(), structure: "fn_exit", point: Some(*point), route, call, never_returns,
                sites: vec![site], ..Default::default() });
        }
    }

    passing
}

/// Stage 3 of `BodyModel::place`: computes `own_join_cells`, inserts branch-join
/// observations and boundaries, evaluates `forks(...)` per branch (including
/// D59 panic/never departures), and emits fork/join control boundaries.
fn collect_branch_joins_and_forks(p: &PlaceCtx<'_>, st: &mut PlaceState, arena: &mut SiteArena) -> BranchForkInfo {
    let i = p.input;
    let (column, locals, samples, fork_rows, terminals, table, function, joins_at, continuations, resumes, branch_rows, end_rows, after_join, arm_ends, routes) = (
        i.column, i.locals, i.samples, i.fork_rows, i.terminals, i.table, i.function, i.joins_at, i.continuations, i.resumes, i.branch_rows, i.end_rows, i.after_join, i.arm_ends, i.routes,
    );
    let place_ix = p.place_ix;
    let PlaceState {
        boundaries, per_leg, cell_after, join_cells, boundary_legs, join_marks,
        join_sites, seam_tags, parents, branches, ..
    } = st;
    let mut joins = Vec::new();
    let mut arm_joins = Vec::new();
    // (lfN: the branches the model forks this place at, by key.)
    let mut forked_keys: BTreeSet<BranchId> = BTreeSet::new();
    // (The arms a panic leaves with this place dropped, by branch key
    // and arm: `plan_branches` divides the place there.)
    let mut departures: BTreeSet<(BranchId, usize)> = BTreeSet::new();
    // (A compiler temporary whose creation the model states is a place
    // like a variable's from there on: TEMP.)
    let tracked = column.synthetic.is_none() || boundaries.iter().any(|b| b.effects.contains(&EffectKind::Init));
    // The place's own cell at each branch's join (`PlaceBranch::join_cell`).
    let mut own_join_cells: BTreeMap<BranchId, Permission> = BTreeMap::new();
    for (branch, arms) in branches.iter() {
        if let Some(cell) = table.row_plan_join(function, column, *branch) {
            own_join_cells.insert(branch_key(*branch), Drawn::of(cell.cell).permission());
        }
        let exits: Vec<Option<Permission>> = arms.iter()
            .map(|arm| table.row_plan_arm(function, column, *arm, true).map(|cell| Drawn::of(cell.cell).permission())).collect();
        // After the branch, the leg it left continues from the joined
        // cell: its state before the branch doesn't carry across it.
        // (A branch the table has no join row for, such as a match whose
        // value is stored, joins where MIR's join location is.)
        let mir_join_row = joins_at(*branch).and_then(|at| samples.iter()
            .find(|s| point_locations(s.input).contains(&at) || point_locations(s.output).contains(&at)).map(|s| s.row));
        let _ = mir_join_row; // (tried as a fallback join row: more regressions than fixes; see the report)
        // (The join is drawn where the branch expression ends, when that
        // comes before the table's join row.)
        let end_row = end_rows.iter().find(|(b, _)| b == branch).map(|(_, end)| *end).filter(|_| joins_at(*branch).is_some());
        let join_row = match (table.join_row(function.body, *branch), end_row) {
            (Some(row), Some(end)) => Some(row.min(end)),
            (row, end) => row.or(end),
        }.map(|join| join_below_arms(*branch, join, arm_ends, end_rows));
        // A resumed/undivided arm can suppress the geometric join
        // seam, but not the compiler join's explanation on its stroke.
        if let Some(join) = join_row {
            for (_, parent) in parents.iter().filter(|(b, _)| b == branch) {
                join_cells.entry((parent.clone(), join)).or_default().push(*branch);
            }
        }
        // (A loop's test whose arm goes on as the leg it left has no join
        // on that leg: the arm's own path is the leg past the loop.)
        let continued = continuations.iter().any(|a| a.branch == *branch);
        if let Some(join) = join_row.filter(|_| !continued && !resumes.iter().any(|(r, _)| r.branch == *branch)) {
            let join_ref = table.row_plan_join(function, column, *branch).map(|_| CellRef::Join(*branch))
                .or_else(|| joins_at(*branch).and_then(|at| table.row_plan_cell(function, column, SegmentPoint::Before(at)).map(|_| CellRef::Point(SegmentPoint::Before(at)))));
            let joined = table.row_plan_join(function, column, *branch).map(|cell| Drawn::of(cell.cell).permission())
                .or_else(|| joins_at(*branch).and_then(|at| table.row_plan_cell(function, column, SegmentPoint::Before(at)))
                    .map(|cell| Drawn::of(cell.cell).permission()))
                .or_else(|| exits.iter().flatten().next().filter(|first| exits.iter().flatten().all(|e| e == *first)).cloned());
            let join_at = joins_at(*branch);
            for (_, parent) in parents.iter().filter(|(b, _)| b == branch) {
                let route = arena.route(leg_arm_list(parent).into_iter().map(|(branch, index)| ArmId { branch, index }).collect(), parent);
                let site = arena.site(place_ix, SiteOrigin::Control { branch: Some(branch_key(*branch)), role: "join", point: join_at.map(SegmentPoint::Before) },
                    route, join, join_ref, join_ref, Vec::new());
                let points = per_leg.entry(parent.clone()).or_default();
                // Before the first point after the join (in MIR order on
                // the join's own row), after every earlier one.
                let at = (0..points.len()).find(|&i| points[i].row > join
                    || points[i].row == join && points[i].at.zip(join_at).is_some_and(|(l, j)| after_join(l, j)))
                    .unwrap_or(points.len());
                points.insert(at, Observation { row: join, state: joined.clone(), at: join_at, site });
                join_sites.entry(branch_key(*branch)).or_default().insert(site);
                // (txfix16 C012: the join is the leg's last point on its
                // row, after an earlier one there, `if flag { h.r = … }
                // else { h.r = &a; }` on one line after the condition's
                // point: the row's cell after is the joined one, as the
                // observation order above says, not the cell before the
                // arms ran.)
                let last_on_row = !points[at + 1..].iter().any(|o| o.row == join);
                if let Some(cref) = join_ref {
                    if last_on_row { cell_after.insert((parent.clone(), join), cref); }
                    else { cell_after.entry((parent.clone(), join)).or_insert(cref); }
                }
                join_marks.push((join, parent.clone()));
                seam_tags.push((parent.clone(), join, "join"));
            }
            // (Where the joined cell's value differs from an arm's edge
            // into the join, whether it holds one or all of it, the join
            // changes the place: a dot of its own, drawn on the lane it
            // is on when the branch doesn't divide it.)
            let changed = tracked && joined.as_ref().is_some_and(|j| exits.iter().flatten().any(|e| (e.init, e.partial) != (j.init, j.partial)));
            if changed {
                for (_, parent) in parents.iter().filter(|(b, _)| b == branch) {
                    let route = arena.route(leg_arm_list(parent).into_iter().map(|(branch, index)| ArmId { branch, index }).collect(), parent);
                    let site = arena.site(place_ix, SiteOrigin::Control { branch: Some(branch_key(*branch)), role: "join", point: join_at.map(SegmentPoint::Before) },
                        route, join, join_ref, join_ref, Vec::new());
                    boundaries.push(ModelBoundary { row: join, leg: parent.clone(), structure: "join", changed: true,
                        branch: Some(branch_key(*branch)), point: join_at.map(SegmentPoint::Before), sites: vec![site], ..Default::default() });
                }
            }
        }
        // A liveness-only difference between the arms doesn't fork (m167).
        let exits: Vec<Option<Permission>> = exits.into_iter()
            .map(|e| e.map(|p| Permission { reference_live: None, ..p })).collect();
        // (A place no arm's cells mention isn't in this branch at all.)
        if exits.iter().all(Option::is_none) && !boundary_legs.iter().any(|leg| leg.contains(branch)) { continue; }
        // (A variable declared before the branch and assigned in some
        // of its arms, `let s; if c { s = … }`, exists at the fork too: its
        // arms leave it with and without a value, and the join says so.)
        // (Likewise one moved before the branch, `drop(z); match y { _ if
        // { z = …; … } => …, _ => … }`.)
        let declared = tracked && arms.iter().any(|arm| table.row_plan_fork(function, column, *arm)
            .is_some_and(|cell| matches!(Drawn::of(cell.cell).init, Init::Unassigned | Init::Moved)))
            && exits.iter().flatten().any(Permission::has_value) && exits.iter().flatten().any(|e| !e.has_value());
        // D16: two or more arms that each change the place on their way
        // to the join (each reaches it in a state other than the one it
        // was entered with) are drawn on lanes of their own, so each
        // arm's value has its own stroke to the join, whatever the place
        // held at the fork (`a` moved, then given a value in each arm).
        // (A place first given its value in the arms, `let x = if …`,
        // is divided by the plan's `deferred` rule, with no fork mark.)
        let changing = column.synthetic.is_none() && arms.iter().filter(|arm| {
            let cell = |joining| table.row_plan_arm(function, column, **arm, joining).map(|c| Drawn::of(c.cell).permission());
            matches!((cell(false), cell(true)), (Some(entry), Some(exit)) if entry.init != Init::Unassigned
                && (entry.init, entry.partial) != (exit.init, exit.partial))
        }).count() >= 2;
        let on_entry = declared || changing || arms.iter().any(|arm| table.row_plan_fork(function, column, *arm)
            .is_some_and(|cell| Drawn::of(cell.cell).has_value()));
        // (Arms that leave a reference with different loans of parts of
        // its referent, which its style doesn't show, divide it too:
        // each arm's stroke then states its own, #1073.)
        let fork_exits: Vec<Option<(Permission, Vec<usize>)>> = arms.iter().zip(&exits).map(|(arm, exit)| exit.clone().map(|p| {
            let parts = table.row_plan_arm(function, column, *arm, true).map(|cell| Drawn::of(cell.cell).lent.iter()
                .filter(|(_, kind)| kind.starts_with("part")).map(|(loan, _)| *loan).collect()).unwrap_or_default();
            (p, parts)
        })).collect();
        // D59 (lanerev §3.4, D47/D48 for panics only): an arm that no
        // path leaves by its join but a panic the program writes there,
        // whose unwind drops this place (`Routes::panic_departures`),
        // departs with the place dropped: it ends in another state than
        // the arm that goes on, and the place forks (the drop then ends
        // the arm's lane, and the other arm's goes on to the join).
        // rgap2 (D29): likewise an arm a `-> !` call ends while the place
        // holds a value (`Routes::never_departures`): its lane ends at
        // the call, whose mark says what happens to the place; the
        // exit state only tells that arm from the one that goes on.
        let fork_exits: Vec<Option<(Permission, Vec<usize>)>> = arms.iter().zip(fork_exits).map(|(arm, exit)| exit.or_else(|| {
            let departs = terminals.iter().any(|(_, leg, point)| leg.contains(arm)
                && point_locations(*point).first().is_some_and(|&at| locals.iter().any(|&l| routes.panic_departures.contains(&(at, l))
                    || routes.never_departures.contains(&(at, l)) && !routes.never_on_shared_row.contains(&at)
                        && table.row_plan_cell(function, column, *point).is_some_and(|c| Drawn::of(c.cell).has_value()))));
            if departs { departures.insert((branch_key(arm.branch), arm.index)); }
            departs.then(|| (Permission { init: Init::Departed, partial: false, shared: false, mutable: false, reference_live: None, reserved: false }, Vec::new()))
        })).collect();
        // (A `while` test that drops this temporary on both of its edges
        // doesn't divide it: neither edge carries it on,
        // `Routes::operand_drops`.)
        if !i.dropped_by_test(*branch) && forks(branch, on_entry, &boundary_legs, &fork_exits) {
            forked_keys.insert(branch_key(*branch));
            let join = table.join_row(function.body, *branch).map(|join| join_below_arms(*branch, join, arm_ends, end_rows));
            joins.push(join);
            arm_joins.push(join.or_else(|| branch_rows.get(&crate::facts::draw_model::branch_key(*branch)).and_then(|(_, j)| *j)));
            // The fork and join are dots of this place's own.
            // (lfN, R9/D29: a branch with no switch fact of its own, a
            // `?`'s match, forks on the row the branch's rows give it, as
            // its join falls back to them: a fork is a mark.)
            let fork = fork_rows.iter().find(|(b, _)| b == branch).map(|(_, row)| *row)
                .or_else(|| branch_rows.get(&crate::facts::draw_model::branch_key(*branch)).and_then(|(f, _)| *f));
            let join = arm_joins.last().copied().flatten();
            for (row, structure) in [(fork, "fork"), (join, "join")] {
                let Some(row) = row else { continue };
                // (The branch's own fork or join: a control site of the
                // place, on no leg of its own until the plan gives it one.)
                let route = arena.route(Vec::new(), &Leg::default());
                let site = arena.site(place_ix, SiteOrigin::Control { branch: Some(branch_key(*branch)), role: structure, point: None },
                    route, row, None, None, Vec::new());
                boundaries.push(ModelBoundary { row, structure, branch: Some(branch_key(*branch)), sites: vec![site], ..Default::default() });
            }
        }
    }

    BranchForkInfo { tracked, joins, arm_joins, forked_keys, departures, own_join_cells }
}

/// Stage 4 of `BodyModel::place`: resolves break `targets`, inserts `loop_exits`
/// and S2 binding-completion (`completion`) observations/boundaries, merges
/// loop-head back edges, and adds checked-only `dead_points` observations.
fn apply_targets_completions_loops_and_dead(p: &PlaceCtx<'_>, st: &mut PlaceState, arena: &mut SiteArena) {
    let i = p.input;
    let (name, column, locals, samples, table, function, continuations, resumes, targets, nesting, dominates, after_join, dead_points, let_bindings, routes) = (
        i.name, i.column, i.locals, i.samples, i.table, i.function, i.continuations, i.resumes, i.targets, i.nesting, i.dominates, i.after_join, i.dead_points, i.let_bindings, i.routes,
    );
    let place_ix = p.place_ix;
    let PlaceState {
        boundaries, per_leg, cell_after, join_marks, loop_exits, merge_sites,
        merge_causes, dead_sites, seam_tags, loop_heads_at, ..
    } = st;
    // Break targets: the merged cell on the leg that goes on.
    // (The place's completed binding occurrence, `BindingCompletion`:
    // every local of the place's binds there.)
    let completion = locals.first().and_then(|first| let_bindings.completions.get(first))
        .filter(|done| locals.iter().all(|l| let_bindings.completions.get(l).is_some_and(|d| d.reads == done.reads)));
    for (to, row, leg, incoming) in targets {
        let at = Some(*to);
        // (A break target that is the binding's completed read, `let s =
        // 'b: { … };`, is where the initializer ends.)
        let row = &completion.filter(|done| done.reads.contains(to)).map_or(*row, |done| done.row.max(*row));
        // (The leg that goes on arrives last, by its own edge, on a row
        // above the target's: its line keeps that edge's loans down to
        // the row where the loop or block ends and the routes meet. The
        // other routes' loans don't hold on its own rows, F014.)
        let arriving = samples.iter().find(|s| s.row == *row && s.leg == *leg && incoming.contains(&s.output)
            && matches!(s.output, SegmentPoint::Edge { to: t, .. } if t == *to));
        let target_row = arriving.and(routes.target_rows.get(to).copied()).filter(|target| target > row);
        let own = target_row.and(arriving).and_then(|s| table.row_plan_cell(function, column, s.output)).map(|c| Drawn::of(c.cell).permission());
        // (At the target the resumed arm is over: the leg is its parent's.)
        let mut leg: Vec<SourceArm> = leg.iter().copied().filter(|arm| !continuations.contains(arm)
            && !resumes.iter().any(|(r, _)| r == arm)).collect();
        // (The samples' canonical order.)
        {
            leg.sort_by_key(|arm| (nesting.iter().find(|(b, _)| *b == arm.branch).map_or(usize::MAX, |(_, d)| *d),
                arm.branch.local_id.as_usize(), arm.index));
        }
        let merged = table.row_plan_cell(function, column, SegmentPoint::Before(*to)).map(|c| Drawn::of(c.cell).permission())
            .or_else(|| merge_permissions(&incoming.iter()
                .filter_map(|&p| table.row_plan_cell(function, column, p).map(|c| Drawn::of(c.cell).permission())).collect::<Vec<_>>()));
        if merged.is_none() { continue; }
        // (Only its loans: a move on another route still makes the place
        // maybe moved from the arrival on, and is drawn so.)
        let own = own.filter(|own| merged.as_ref().is_some_and(|m| m.init == own.init && m.partial == own.partial && m != own));
        // geoM (M1): where the incoming edges leave the place in different
        // states (a `break` that skips a move, a value given on one route
        // only), the routes meet where the block or loop ends: the merge
        // is a join of its own there, which the `break`'s path reaches
        // beside the code it skips (`lane_plan`'s break jump).
        let incoming_cells: Vec<Permission> = incoming.iter()
            .filter_map(|&p| table.row_plan_cell(function, column, p).map(|c| Drawn::of(c.cell).permission())).collect();
        let differs = incoming_cells.iter().any(|c| (c.init, c.partial) != (incoming_cells[0].init, incoming_cells[0].partial));
        // (Where the block or loop the `break`s leave ends: the last row
        // written for it, `Routes::break_ends`.)
        let break_end = incoming.iter().filter_map(|&p| samples.iter().find(|s| s.output == p)).flat_map(|s| s.leg.iter())
            .filter_map(|a| routes.break_ends.get(&leg_label(&[*a])).copied()).max();
        let merge_row = break_end.filter(|t| differs && *t >= *row && own.is_none());
        let row = &merge_row.or(own.as_ref().and(target_row)).unwrap_or(*row);
        let target_cell = table.row_plan_cell(function, column, SegmentPoint::Before(*to)).is_some().then_some(CellRef::Point(SegmentPoint::Before(*to)));
        if let Some(cref) = target_cell {
            cell_after.entry((leg_label(&leg), *row)).or_insert(cref);
        }
        let route = arena.route(leg.iter().map(arm_id).collect(), &leg_label(&leg));
        let site = arena.site(place_ix, SiteOrigin::Point { point: SegmentPoint::Before(*to), why: "break_target" }, route, *row, target_cell, target_cell, Vec::new());
        loop_exits.push((leg_label(&leg), *row, merged, at, site));
        if merge_row.is_some() {
            merge_sites.insert(site);
            let moved = incoming_cells.iter().any(|c| c.init == Init::Moved);
            let unassigned = incoming_cells.iter().any(|c| c.init == Init::Unassigned);
            if let Some(why) = EmptyCause::single(moved, unassigned) { merge_causes.insert(site, why); }
        }
        // (Inserted after the merged state, so before it: an exit lands
        // ahead of the target row's points after the join.)
        if own.is_some() {
            let carried = arena.derived(place_ix, "arrival", Some(site), route, *row);
            loop_exits.push((leg_label(&leg), *row, own, at, carried));
        }
        seam_tags.push((leg_label(&leg), *row, "break_target"));
    }
    for (parent, row, state, exit_at, site) in std::mem::take(loop_exits) {
        let points = per_leg.entry(parent.clone()).or_default();
        let at = (0..points.len()).find(|&i| points[i].row > row
            || points[i].row == row && points[i].at.zip(exit_at).is_some_and(|(l, j)| after_join(l, j)))
            .unwrap_or(points.len());
        points.insert(at, Observation { row, state, at: exit_at, site });
        join_marks.push((row, parent.clone()));
    }
    // S2: where a staged binding comes into existence, its `let`'s end:
    // on the leg of its first point there with a value (the join, the
    // break target, the code after the initializer). The boundary there
    // (a join's) states it, else a dot of its own.
    if let Some(done) = completion.filter(|_| boundaries.iter().any(|b| b.staged.is_some())) {
        // (Not an arm's edge into the completed read, while a point after
        // it exists: several ways out can meet at the `let`'s end, and the
        // binding goes on on the leg of the code they meet in.)
        // (Nor the arm's code before that edge, on the `let`'s last row: a
        // block-local's storage, cleaned up as the `break` leaves. Such code
        // is on one of the ways to the read, neither before it on every
        // path nor after it.)
        let arrives = |o: &Observation| done.reads.first().is_some_and(|read| match arena.point(o.site) {
            Some(SegmentPoint::Edge { to, .. }) if to == *read => true,
            Some(point) => point_locations(point).iter().all(|l| !dominates(l.block, read.block) && !dominates(read.block, l.block)),
            None => false,
        });
        let first_point = |arrivals: bool| per_leg.iter().filter_map(|(label, points)| points.iter()
            .find(|o| o.row >= done.row && o.state.as_ref().is_some_and(Permission::has_value) && (arrivals || !arrives(o)))
            .map(|o| (o.row, label.len(), label.clone()))).min();
        let first = Some(false).filter(|_| crate::text_oracle::v2::enabled()).and_then(first_point).or_else(|| first_point(true));
        // (A store on the `let`'s last row already gives the binding its
        // value where it comes into existence.)
        let stored_there = boundaries.iter().any(|b| b.row == done.row && b.staged.is_none() && b.effects.contains(&EffectKind::Init));
        if let Some((first_row, _, leg)) = first.filter(|_| !stored_there) {
            let row = done.row;
            // (No MIR of the place's on the `let`'s last row, `};` after
            // a loop: the binding's line starts there, in the state its
            // completed read sees.)
            // (The completed read is the binding's site: the arena's
            // observation of the place where its `let` finishes.)
            let at = done.reads.first().copied();
            let read_cell = at.and_then(|at| table.row_plan_cell(function, column, SegmentPoint::Before(at)));
            let read_ref = at.filter(|_| read_cell.is_some()).map(|at| CellRef::Point(SegmentPoint::Before(at)));
            let route = arena.route(leg_arm_list(&leg).into_iter().map(|(branch, index)| ArmId { branch, index }).collect(), &leg);
            let site = at.map(|at| arena.site(place_ix, SiteOrigin::Point { point: SegmentPoint::Before(at), why: "binding_completion" },
                route, row, read_ref, read_ref, Vec::new()));
            if first_row > row {
                let points = per_leg.entry(leg.clone()).or_default();
                let state = read_cell.map(|c| Drawn::of(c.cell).permission())
                    .or_else(|| points.iter().find(|o| o.row == first_row).and_then(|o| o.state.clone()));
                let index = points.iter().position(|o| o.row > row).unwrap_or(points.len());
                let site = site.unwrap_or_else(|| arena.derived(place_ix, "binding_completion", None, route, row));
                points.insert(index, Observation { row, state, at, site });
                if let Some(cref) = read_ref {
                    cell_after.entry((leg.clone(), row)).or_insert(cref);
                }
            }
            match boundaries.iter_mut().find(|b| b.row == row && b.leg == leg && (b.structure == "join" || b.selection.is_dot() && !b.effects.is_empty())) {
                Some(b) => b.binds = Some(done.init),
                None => {
                    boundaries.push(ModelBoundary { row, leg, structure: "bind", binds: Some(done.init), changed: true, at,
                        point: at.map(SegmentPoint::Before), sites: site.into_iter().collect(), ..Default::default() });
                }
            }
        }
    }
    // A loop's head, where the state the loop is entered with and the
    // state its body goes round with meet: the merged cell from the
    // loop's first line on, on the leg that observes the head.
    for lp in routes.loops.iter().filter(|lp| lp.goes_round) {
        let Some(head) = lp.head_at else { continue };
        // (The leg of the head's own observation, else of the edge that
        // enters the loop.)
        let entry = samples.iter().find_map(|s| match s.output {
            SegmentPoint::Edge { from, to } if to == head && !dominates(head.block, from.block) => Some(from),
            _ => None,
        });
        let observes = |ats: &Vec<Observation>, at| ats.iter().any(|o| o.at == Some(at));
        let Some(label) = per_leg.iter().find(|(_, ats)| observes(ats, head))
            .or_else(|| entry.and_then(|from| per_leg.iter().find(|(_, ats)| observes(ats, from))))
            .map(|(l, _)| l.clone()) else { continue };
        // (Its incoming edges: the one that enters the loop, with a
        // value, and the back edges; where one of these goes round with
        // the value moved out, the place may have been moved at the head.)
        let cell_of = |s: &&Sample| table.row_plan_cell(function, column, s.output).map(|c| Drawn::of(c.cell).permission());
        let incoming: Vec<&Sample> = samples.iter().filter(|s| matches!(s.output, SegmentPoint::Edge { to, .. } if to == head)).collect();
        let back = |s: &&&Sample| matches!(s.output, SegmentPoint::Edge { from, .. } if dominates(head.block, from.block));
        let entered = incoming.iter().filter(|s| !back(s)).filter_map(cell_of).collect::<Vec<_>>();
        let round = incoming.iter().filter(back).filter_map(cell_of).collect::<Vec<_>>();
        if let Some(cell) = round.first().filter(|cell|
            round.len() == incoming.iter().filter(back).count()
                && round.iter().all(|s| s == *cell && s.reserved == cell.reserved)
        ) {
            st.repeating.insert((label.clone(), head), cell.clone());
        }
        // (A merge that may leave the place without its value: one
        // moved round, or given round to a place entered without one.
        // geo7d: or a part moved round to a place entered whole, `p.name`
        // moved at the end of the body: from the second pass on the part
        // may have been moved out, and the rest is still usable.)
        if entered.is_empty() || round.is_empty() { continue; }
        let Some(merged) = merge_permissions(&entered.iter().chain(&round).cloned().collect::<Vec<_>>()) else { continue };
        let part_round = merged.partial && merged.has_value() && entered.iter().all(|p| p.init == Init::Own && !p.partial)
            && round.iter().any(|p| p.partial);
        if !part_round && (merged.init != Init::Maybe || merged.partial) || entered.iter().any(|p| p.init == Init::Maybe) { continue; }
        let route = arena.route(leg_arm_list(&label).into_iter().map(|(branch, index)| ArmId { branch, index }).collect(), &label);
        let site = arena.site(place_ix, SiteOrigin::Point { point: SegmentPoint::Before(head), why: "loop_head" }, route, lp.head, None, None, Vec::new());
        let points = per_leg.entry(label.clone()).or_default();
        let at = (0..points.len()).find(|&i| points[i].row > lp.head).unwrap_or(points.len());
        // (geo7d: the part moved round is said with the cell the leg
        // reaches next, which names what may have been moved out: the
        // line from the head reads it, as the join's mark does.)
        if part_round {
            if let Some(cref) = points.get(at).and_then(|next| cell_after.get(&(label.clone(), next.row))).copied() {
                cell_after.insert((label.clone(), lp.head), cref);
            }
        }
        points.insert(at, Observation { row: lp.head, state: Some(merged), at: Some(head), site });
        boundaries.push(ModelBoundary { row: lp.head, leg: label.clone(), structure: "join", changed: true, looped: Some(*lp), sites: vec![site], ..Default::default() });
        loop_heads_at.push((label, lp.head, *lp));
    }
    // A row that never runs, inside a leg's span: the checked path's
    // state there, on the deepest leg that spans it.
    for &(row, point) in dead_points {
        if per_leg.values().flatten().any(|o| o.row == row) { continue; }
        // (With no cell there and no code of the row naming the place,
        // nothing is claimed: no point, so the line takes its
        // neighbours' state across, as on a row with no MIR; stopping it
        // drew the place gone where it isn't. Code that names it can
        // assign or move it on the checked path: the line stops.)
        let cell = table.row_plan_cell(function, column, point).map(|cell| Drawn::of(cell.cell).permission());
        let names_it = routes.dead_row_locals.get(&row).is_some_and(|named| !named.is_disjoint(locals));
        if cell.is_none() && !names_it { continue; }
        // (S2: inside a staged initializer, where the binding's points
        // before its `let` finishes are no line: its staged stores.)
        let staged_before = boundaries.iter().any(|b| b.row < row && b.staged.is_some_and(|sb| row < sb.row));
        let spans = |points: &Vec<Observation>| points.iter().any(|o| o.row < row && o.state.is_some())
            && points.iter().any(|o| o.row > row);
        let Some(label) = per_leg.iter().filter(|(_, p)| spans(p) || staged_before && p.iter().any(|o| o.row > row)).map(|(l, _)| l.clone())
            .max_by_key(|l| l.len()) else { continue };
        let route = arena.route(leg_arm_list(&label).into_iter().map(|(branch, index)| ArmId { branch, index }).collect(), &label);
        let cref = cell.is_some().then_some(CellRef::Point(point));
        let site = arena.site(place_ix, SiteOrigin::Point { point, why: "never_runs" }, route, row, cref, cref, Vec::new());
        dead_sites.insert(site);
        let points = per_leg.get_mut(&label).expect("leg");
        // (Inside a staged initializer the checked path's line leaves the
        // last staged store's dot, which it stages the value from.)
        if !spans(points) {
            let from = boundaries.iter().filter(|b| b.row < row && b.staged.is_some_and(|sb| row < sb.row)).map(|b| b.row).max();
            if let Some(i) = from.and_then(|from| points.iter().rposition(|o| o.row == from && o.state.is_none())) { points[i].state = cell.clone(); }
        }
        let at = (0..points.len()).find(|&i| points[i].row > row).unwrap_or(points.len());
        points.insert(at, Observation { row, state: cell, at: point_locations(point).first().copied(), site });
        cell_after.entry((label, row)).or_insert(CellRef::Point(point));
    }
    if debug().model_dump.as_deref().is_some_and(|v| v == &name[..]) {
        for (label, points) in per_leg.iter() {
            eprintln!("DUMP {name} leg [{label}] points {:?}", points.iter().map(|o| (o.row, o.state.as_ref().map(|p| p.init))).collect::<Vec<_>>());
        }
        eprintln!("DUMP {name} dead {:?} cells {:?}", dead_points, dead_points.iter().map(|(_, p)| table.row_plan_cell(function, column, *p).map(|c| Drawn::of(c.cell).permission().init)).collect::<Vec<_>>());
        eprintln!("DUMP {name} rowcells {:?}", table.row_cells(function, column, &[]).map(|(line, i, o, _, b)| (line, i.map(|c| Drawn::of(c.cell).permission().init), o.map(|c| Drawn::of(c.cell).permission().init), b)).collect::<Vec<_>>());
        eprintln!("DUMP {name} resumes {:?} targets {:?}", resumes.iter().map(|(a, _)| leg_label(&[*a])).collect::<Vec<_>>(),
            targets.iter().map(|(t, r, l, _)| (*t, *r, leg_label(l))).collect::<Vec<_>>());
    }

}

/// Stage 5 of `BodyModel::place`: emits D9/D10 returning-arm and `arm_jumps`
/// exit boundaries, fills unobserved observation gaps, detects D9 liveness ends
/// between samples, builds `legs`/`holes`/`unobserved_rows`, and assigns
/// boundary arm identities and per-row MIR ranks.
fn build_leg_intervals_and_terminals(p: &PlaceCtx<'_>, st: &mut PlaceState, arena: &mut SiteArena) -> LegIntervals {
    let i = p.input;
    let (column, locals, samples, table, function, returning_arms, dead_points, exit_storage_ends, arm_jumps, routes) = (
        i.column, i.locals, i.samples, i.table, i.function, i.returning_arms, i.dead_points, i.exit_storage_ends, i.arm_jumps, i.routes,
    );
    let place_ix = p.place_ix;
    let PlaceState {
        boundaries, per_leg, join_marks, ..
    } = st;
    let mut holes = Vec::new();
    let mut legs = BTreeMap::new();
    crate::work::work(crate::work::Work::Legs, per_leg.len() * per_leg.len() + per_leg.values().map(Vec::len).sum::<usize>());
    let row_points = leg_row_states(&per_leg);
    // D9/D10 terminal: a leg whose last arm returns from the function
    // ends the place there; a scope-end boundary at its last row, unless
    // one is there already.
    for (label, points) in per_leg.iter() {
        let Some(last_arm) = label.0.last().map(|&a| Leg(vec![a])) else { continue };
        // (Or one that breaks or continues past the end of the place's
        // storage.)
        let breaks_out = exit_storage_ends.iter().any(|(a, ended)| leg_label(&[*a]) == last_arm && ended.iter().any(|l| locals.contains(l)));
        let returning = returning_arms.iter().any(|a| leg_label(&[*a]) == last_arm);
        if !returning && !breaks_out { continue; }
        // (Its last row that runs where the place is still in scope
        // after it: a row that never runs, the `else` of an irrefutable
        // `if let` after the arm returned, is no point where the path
        // ends when another path observes the place below it.)
        let dead = |o: &Observation| dead_points.iter().any(|(r, _)| *r == o.row);
        let Some(tail) = points.last() else { continue };
        let outlives = dead(tail) && per_leg.values().flatten().any(|o| o.row > tail.row && !dead(o) && o.state.is_some());
        let Some(last) = (if outlives { points.iter().rev().find(|o| !dead(o)) } else { Some(tail) }) else { continue };
        let row = last.row;
        if last.state.is_none() { continue; }
        let unbound = last.at.is_some_and(|at| p.pending(at));
        // (Only where the path ends: a leg the place goes on from, on a
        // deeper arm such as a `?`'s continuing arm, isn't left here.)
        if !path_ends(&row_points, label, row) { continue; }
        // (Nor where the path ends at the join of a branch one of its
        // arms is in, a `?`'s continuing arm inside or before an `if`'s:
        // a leg label's last arm is not its innermost, and the path goes
        // on past that join.)
        if routes.joining.iter().any(|(arms, joined)| label.0.iter().any(|a| joined.0.as_slice() == std::slice::from_ref(a))
            && label.0.iter().all(|a| arms.contains(&Leg(vec![*a])))) { continue; }
        // (Nor where the path runs on into the place's own line: the
        // end of a `try` block, or the code after a branch near the
        // function's end, is the next thing a shorter leg observes. The
        // place's scope ends where that line's does.)
        let arms: BTreeSet<&(BranchId, usize)> = label.0.iter().collect();
        let shorter = per_leg.iter().filter(|(other, _)| {
            let theirs: BTreeSet<&(BranchId, usize)> = other.0.iter().collect();
            theirs.len() < arms.len() && theirs.is_subset(&arms)
        });
        let next = shorter.flat_map(|(_, points)| points.iter().filter(|o| o.row > row)).map(|o| o.row).min();
        let rejoins = next.is_some_and(|next| routes.return_chains.get(&last_arm).is_some_and(|chain|
            per_leg.iter().filter(|(other, _)| {
                let theirs: BTreeSet<&(BranchId, usize)> = other.0.iter().collect();
                theirs.len() < arms.len() && theirs.is_subset(&arms)
            }).flat_map(|(_, points)| points.iter().filter(|o| o.row == next))
                .any(|o| o.at.is_some_and(|at| chain.contains(&at.block)))));
        if returning && !breaks_out && rejoins { continue; }
        // A temporary already destroyed on this leg has no scope
        // left to end at a subsequent return.
        if last.state.as_ref().is_some_and(|s| s.init == Init::Unassigned)
            && boundaries.iter().any(|b| b.leg == *label && b.row != row && b.effects.contains(&EffectKind::TempDrop)) {
            continue;
        }
        let ends = |b: &ModelBoundary| b.row == row && b.leg == *label && (b.structure == "fn_exit"
            || b.effects.iter().any(|e| matches!(e, EffectKind::ScopeEnd | EffectKind::StorageDead | EffectKind::Drop)));
        if !boundaries.iter().any(ends) {
            // (Its route: the exit written in the arm, a `return` for a
            // returning arm whose exit is no written one.)
            let mut route = routes.arm_route(&last_arm, row, returning);
            // (The place's scope ends on the path only where the exit
            // leaves it: a place declared outside the loop or block a
            // `break` leaves goes on past it, on that path too.)
            let outlives = routes.break_targets.get(&last_arm).is_some_and(|targets| !locals.iter()
                .any(|l| routes.decl_spans.get(l).is_some_and(|d| targets.iter().any(|t| t.contains(*d)))));
            if let Some(route) = route.as_mut() { route.outlived = outlives; }
            let effects = if outlives { BTreeSet::new() } else { BTreeSet::from([EffectKind::ScopeEnd]) };
            // (The path's end after its last observation: a derived site
            // of it, at the leg's last row.)
            let site = arena.derived(place_ix, "path_end", Some(last.site), arena.get(last.site).route, row);
            boundaries.push(ModelBoundary { unbound, row, leg: label.clone(), effects, structure: "fn_exit", route, sites: vec![site], ..Default::default() });
        }
    }
    // A leg whose last arm ends with a `break` or `continue` of its own
    // leaves on that row, whatever it drops on the way out: the exit
    // (no effect of its own) marks where its path ends.
    for (label, points) in per_leg.iter() {
        let Some(last_arm) = label.0.last().map(|&a| Leg(vec![a])) else { continue };
        let Some(row) = arm_jumps.iter().find(|(a, _)| leg_label(&[*a]) == last_arm).map(|(_, row)| *row) else { continue };
        let Some(last_obs) = points.last() else { continue };
        let last = last_obs.row;
        if last > row || !path_ends(&row_points, label, last)
            || boundaries.iter().any(|b: &ModelBoundary| b.row == row && b.leg == *label && b.structure == "fn_exit") { continue; }
        let site = arena.derived(place_ix, "arm_jump", Some(last_obs.site), arena.get(last_obs.site).route, row);
        boundaries.push(ModelBoundary { row, leg: label.clone(), structure: "fn_exit", route: routes.arm_route(&last_arm, row, false), sites: vec![site], ..Default::default() });
    }
    // Full sampling: a run of points with no cell between two equal
    // states with a value is the place unchanged where the table has no
    // cell of its own (an edge, a switch); nothing acts on it there.
    // (Not across a row that never runs.)
    let dead_rows: Vec<usize> = dead_points.iter().map(|(row, _)| *row).collect();
    for points in per_leg.values_mut() { fill_unobserved_observations(points, &dead_rows, arena, place_ix); }
    // D9 between samples: a reference whose liveness ends with no sample
    // of its own (no use after its last row, `&mut self` never used)
    // ends its line on its last live row, with that end as a dot. (And
    // one whose last use on a row, `println!("{}", c.x)`, changes no
    // drawn key: the use ends its liveness, with no other dot there.)
    let selected_forks: BTreeSet<BranchId> = boundaries.iter().filter(|b| b.structure == "fork")
        .filter_map(|b| b.branch.clone()).collect();
    for (label, points) in per_leg.iter() {
        for pair in points.windows(2) {
            let ((r1, Some(a)), (r2, Some(b))) = ((&pair[0].row, &pair[0].state), (&pair[1].row, &pair[1].state)) else { continue };
            if r1 > r2 || a.reference_live != Some(true) || b.reference_live != Some(false) { continue; }
            if (Permission { reference_live: None, ..a.clone() }) != (Permission { reference_live: None, ..b.clone() }) { continue; }
            // Consecutive observations on a parent leg can straddle
            // a whole drawn branch. Ending that leg at its selected
            // fork isn't a last use when a successor still needs the
            // reference. Undivided paths retain their own endpoints.
            // Use the switch location and its borrowck edge cells;
            // the display rows alone cannot establish a liveness end.
            if pair[0].at.is_some_and(|at|
                samples.iter().filter(|s| matches!(s.boundary, LegBoundary::ArmEntry(arm)
                    if selected_forks.contains(&branch_key(arm.branch)))
                    && matches!(s.output, SegmentPoint::Edge { from, .. } if from == at)).any(|s|
                    table.row_plan_cell(function, column, s.output)
                        .is_some_and(|c| c.reference_live() == Some(true)))) { continue; }
            if boundaries.iter().any(|x: &ModelBoundary| x.leg == *label && x.row == *r1 && x.selection.is_dot()) { continue; }
            // (Below a fork the parent leg has no line, `None if line ==
            // "quit"` after another arm: an arm's own dot on this row
            // states the end.)
            if crate::text_oracle::v2::enabled() && boundaries.iter().any(|x: &ModelBoundary| x.row == *r1 && x.selection.is_dot()
                && x.leg.0.len() > label.0.len() && x.leg.0.starts_with(&label.0)
                && boundaries.iter().any(|f| f.structure == "fork" && f.row < *r1 && f.branch == Some(x.leg.0[label.0.len()].0))) { continue; }
            // (vfix14b NC8: the two observations straddle arms drawn on
            // their own legs, `match o { Some(x) if x.len() > 1 => { let
            // _r2 = r; } Some(_) => { … r … } None => {} }` observed at the
            // guard's row and next at the join: where an arm's leg still
            // has the reference live after r1, it is used on that path,
            // so r1 is not its last use; the arms' own marks say where it
            // ends. Not at a fork drawn on r1 itself: there the dot names
            // the arm that doesn't use it, or says "some paths" (rtfix1 F7).)
            if !boundaries.iter().any(|x: &ModelBoundary| x.structure == "fork" && x.row == *r1)
                && per_leg.iter().any(|(other, obs)| other.0.len() > label.0.len() && other.0.starts_with(&label.0)
                && obs.iter().any(|o| o.row > *r1 && o.row < *r2
                    && o.state.as_ref().is_some_and(|s| s.reference_live == Some(true)))) { continue; }
            boundaries.push(ModelBoundary { row: *r1, leg: label.clone(), changed: true, attachment: Some(Attachment::LivenessEnd), sites: vec![pair[0].site, pair[1].site], ..Default::default() });
        }
    }
    let row_points = leg_row_states(&per_leg);
    let live = live_rows(&row_points, &join_marks);
    // (The points as the lanes read them, `lane_plan`'s D11 per lane.)
    let lane_points = per_leg.clone();
    let live_within: BTreeSet<usize> = per_leg.values().flatten().filter(|o| o.state.as_ref().is_some_and(live_value)).map(|o| o.row).collect();
    let mut unobserved_rows = BTreeMap::new();
    for (label, points) in row_points {
        let gaps = unobserved(&points, Permission::has_value);
        if !gaps.is_empty() { unobserved_rows.insert(label.clone(), gaps); }
        holes.extend(super::holes(&points, Permission::has_value));
        legs.insert(label, intervals(&without_row_transients(&points)));
    }
    holes.sort_unstable();
    holes.dedup();
    // Typed identities: each boundary's arms (from its leg's components,
    // which are branch keys and arm indices) and its MIR order on its row.
    let mut ranks: BTreeMap<(usize, Leg), usize> = BTreeMap::new();
    for b in boundaries.iter_mut() {
        b.arms = leg_arm_list(&b.leg).into_iter().map(|(branch, index)| ArmId { branch, index }).collect();
        let rank = ranks.entry((b.row, b.leg.clone())).or_insert(0);
        b.rank = *rank;
        *rank += 1;
    }

    LegIntervals { legs, holes, unobserved_rows, live, live_within, lane_points }
}

/// The place's cell table (geo7core), from every routed sample (an exit's
/// tail on that exit's own path), with the exits' own arms
/// (`PlaceCtx::exit_arms`) on their paths.
fn place_cells(p: &PlaceCtx<'_>) -> cells::PlaceCells {
    // geo7core: the place's cell table, from every routed sample (an
    // exit's tail on that exit's own path), on the rows `drawn_row`
    // gives, with the state table's cells at each sample's input and
    // output.
    let i = p.input;
    let (name, samples, function, continuations, rpo, resumes, after_join, routes) = (
        i.name, i.samples, i.function, i.continuations, i.rpo, i.resumes, i.after_join, i.routes,
    );
    let dump = std::env::var("RV3_CELLS_DUMP").is_ok_and(|n| n == name);
    let cell_inputs: Vec<cells::CellInput> = routes.routed.iter().filter_map(|r| {
        let sample = &samples[r.sample];
        let SampleLayout { row, input, output } = p.layout[r.sample];
        // (Code only borrowck's imaginary edges reach, with no cell for
        // the place on either side, observes nothing; with one, it is a
        // checked-only cell, `Cell::runs` false.)
        let runs = point_locations(sample.output).iter().all(|l| routes.runs.contains(&l.block));
        if input.is_none() && output.is_none() && !runs { return None; }
        // (geo7c: no cell on a row above the function's: a location whose
        // span lies outside the body, row 1 of the file, is on no row
        // the body draws.)
        if row < function.line { return None; }
        let at = point_locations(sample.output).first().copied();
        // (The path has left an arm the model's leg rules say it has
        // (`canonical_sample_leg`): a loop arm that goes on after its
        // loop, except on its own code (`Routes::in_arm`), and an arm
        // past its exit edge into the code after it where its branch has
        // no join because the other arms leave (`resumes`).)
        let kept = routes.in_arm.get(&r.sample);
        let mut route: Vec<SourceArm> = r.route.iter().copied()
            .filter(|arm| (!continuations.contains(arm) || kept.is_some_and(|k| k.contains(arm)))
                && !resumes.iter().any(|(a, to)| a == arm && at.is_some_and(|l| after_join(l, *to)))).collect();
        for arm in kept.into_iter().flatten() { if !route.contains(arm) { route.push(*arm); } }
        if dump {
            eprintln!("RV3_CELL_ROUTE {} row {} at {:?} raw [{}] routed [{}] cell [{}] exit {:?} cont [{}] resumes [{}]", r.sample, sample.row, sample.output, leg_label(&sample.leg), leg_label(&r.route), leg_label(&route), r.exit,
                leg_label(continuations), resumes.iter().map(|(a, to)| format!("{}@{to:?}", leg_label(&[*a]))).collect::<Vec<_>>().join(" "));
        }
        // (geo9: an exit with an arm of its own, `PlaceCtx::exit_arms`: its
        // path runs it.)
        let mut route = leg_label(&route);
        if let Some(e) = r.exit.filter(|e| p.exit_arms.contains_key(e)) { route.0.push((cells::exit_arm_key(e), 0)); }
        Some(cells::CellInput { sample: r.sample, path: cells::PathKey { route, exit: r.exit }, row,
            order: (at.map_or(usize::MAX, |l| rpo.get(l.block.index()).copied().unwrap_or(usize::MAX)), at.map_or(0, |l| l.statement_index), 0),
            before: input.map(|i| Drawn::of(i.cell).permission()), after: output.map(|o| Drawn::of(o.cell).permission()), runs })
    }).collect();
    cells::PlaceCells::build(cell_inputs, &routes.exit_points, routes.loops.iter().map(|lp| (lp.head, lp.end)).collect())
}

/// Stage 6 of `BodyModel::place`: builds `arm_cells`/`fork_cells`, the geo7core
/// `PlaceCells` table, `plan_branches`, and `cover`, then applies loop-test/body
/// joins (geoM/geo7d/geo7b), empty-loop extensions (lfQ), and multi-entry arm
/// joins (geoM).
fn build_cells_and_plan_branches(
    p: &PlaceCtx<'_>,
    st: &mut PlaceState,
    passing: &[(Leg, usize, Route)],
    bf: &BranchForkInfo,
    li: &mut LegIntervals,
    cells: cells::PlaceCells,
    arena: &mut SiteArena,
) -> BranchPlanOutput {
    let i = p.input;
    let (name, column, samples, table, function, branch_rows, routes) = (
        i.name, i.column, i.samples, i.table, i.function, i.branch_rows, i.routes,
    );
    let place_ix = p.place_ix;
    let BranchForkInfo { tracked, arm_joins, forked_keys, departures, own_join_cells, .. } = bf;
    let tracked = *tracked;
    let LegIntervals { legs, unobserved_rows, lane_points, .. } = li;
    let PlaceState {
        boundaries, cell_after, carried, join_sites, branches, ..
    } = st;
    // Each arm's entry and exit cells for the place, every arm of the
    // branches its legs pass (`PlaceArm::entry`, `exit`).
    let mut arm_cells: BTreeMap<(BranchId, usize), (Option<Permission>, Option<Permission>)> = BTreeMap::new();
    let mut fork_cells: BTreeMap<BranchId, Permission> = BTreeMap::new();
    let mut arm_real: BTreeMap<(BranchId, usize), rustc_hir::HirId> = BTreeMap::new();
    for (branch, seen) in branches.iter() {
        if let Some(cell) = seen.first().and_then(|arm| table.row_plan_fork(function, column, *arm)) {
            fork_cells.insert(branch_key(*branch), Drawn::of(cell.cell).permission());
        }
        let count = routes.arm_counts.get(&branch_key(*branch)).copied().unwrap_or(0).max(seen.iter().map(|a| a.index + 1).max().unwrap_or(0));
        for index in 0..count {
            let arm = SourceArm { branch: *branch, index };
            // (No edge into the join from an arm that ends in a call
            // that never returns, `Routes::cut_arms`.)
            let cut = routes.cut_arms.contains(&(branch_key(*branch), index));
            let cell = |joining| table.row_plan_arm(function, column, arm, joining).filter(|_| !joining || !cut).map(|c| Drawn::of(c.cell).permission());
            arm_cells.insert((branch_key(*branch), index), (cell(false), cell(true)));
            // (lv3: the arm's own observation on its real entry edge.)
            if table.row_plan_arm_real(function, column, arm).is_some_and(|c| c.cell.is_ok()) {
                arm_real.insert((branch_key(*branch), index), *branch);
            }
        }
    }
    cells::dump(name, &cells);
    // (D13: a `for` loop's head is drawn as one pass of its body,
    // except where the loop's `None` edge keeps the place's value and no
    // pass brings one round: the head's exit then divides the place.)
    let one_pass_heads: BTreeSet<BranchId> = routes.loop_heads.iter()
        .filter(|(_, lp)| !table.exhaustion_keeps_what_pass_ends(function, column, **lp)).map(|(key, _)| key.clone()).collect();
    let mut plan_branches = plan_branches(&legs, &boundaries, &passing, &arm_joins, &forked_keys, branch_rows, &one_pass_heads, &own_join_cells, routes, &arm_cells, &fork_cells, &departures, &cells,
        table.place_value_type(function, column.places).is_some_and(|t| t.copy || t.reference.is_some()), &p.exit_arms,
        &|at| i.ctx.writes.get(&at).is_some_and(|w| w.contains(&rustc_middle::mir::RETURN_PLACE)));
    if crate::text_oracle::v2::enabled() {
        for (key, branch) in &mut plan_branches {
            if let Some(site) = break_loans::divide(i, *key, branch, lane_points, boundaries) {
                join_sites.insert(*key, BTreeSet::from([site]));
            }
        }
    }
    // intG2 (D37.2): a loop test's own join on the loop's closing row
    // (a `while` whose test divides the place, joined at the compiler's
    // join row) is where the loop's exits meet: the test's false edge
    // and every `break`. Its mark states the state they merge into
    // (text only: `looped_exit` is read by the dot's sentence).
    for b in boundaries.iter_mut().filter(|b| b.structure == "join" && !b.merge && b.looped_exit.is_none()) {
        let Some(pb) = b.branch.as_ref().and_then(|key| plan_branches.get(key)) else { continue };
        b.looped_exit = routes.loops.iter().find(|lp| lp.ends && !lp.bare && Some(lp.head) == pb.fork && lp.end == b.row).copied();
    }
    let cover = cover_spans(legs, &plan_branches, unobserved_rows, cell_after, carried);
    // geoM (M1): a loop's test that divides the place (`while`, `while
    // let`) has no join in the source: its arms meet where the loop's
    // exits meet, its closing brace (D30.3). The exit arm joins there,
    // and so does an arm whose way out is a `break` out of the loop; the
    // pass arm goes round there instead (D13). The join's cell merges
    // what arrives: the exit's and the `break`s'.
    if tracked {
        let keys: Vec<BranchId> = plan_branches.iter().filter(|(_, b)| b.divides() && b.join.is_none()).map(|(k, _)| k.clone()).collect();
        for key in keys {
            let pb = &plan_branches[&key];
            // (geo7d, tag M: also a branch in a loop's body every arm of
            // which breaks out of that loop, `if c { drop(t); break; }
            // else { …; break; }`: its arms meet where the loop's exits
            // do, the loop's closing brace, in the state they bring.)
            let target = pb.arms.first().and_then(|a| a.breaks_to).filter(|t| pb.arms.len() > 1 && pb.arms.iter().all(|a| a.breaks_to == Some(*t)));
            let at_head = routes.loops.iter().any(|lp| lp.ends && Some(lp.head) == pb.fork);
            let Some(lp) = routes.loops.iter().find(|lp| lp.ends && Some(lp.head) == pb.fork)
                .or_else(|| target.and_then(|t| routes.loops.iter().filter(|lp| lp.ends && lp.end == t && pb.fork.is_some_and(|f| lp.head <= f && f < lp.end))
                    .min_by_key(|lp| lp.end - lp.head))).copied() else { continue };
            let parent = pb.parent.clone();
            // (The state the parent leg goes on with past the loop, and
            // each rejoining arm's last state in the loop.)
            let Some(after) = lane_points.get(&parent).and_then(|ps| ps.iter().find(|o| o.row >= lp.end)).cloned() else { continue };
            // (For a branch in the body, only where what the place meets
            // next past the loop is its own scope-end cleanup, on the
            // closing row: a line that would otherwise start at its drop.
            // Code past the loop that observes the place is drawn as it is.)
            if !at_head && !boundaries.iter().filter(|b| b.leg == parent && b.row == after.row).all(|b| matches!(b.structure, "cleanup" | "fn_exit")
                && b.effects.iter().all(|e| matches!(e, EffectKind::Drop | EffectKind::ScopeEnd | EffectKind::StorageDead))) { continue; }
            let mut incoming: Vec<Permission> = after.state.iter().cloned().collect();
            let mut arms_upd: Vec<(usize, bool, Option<usize>)> = Vec::new();
            for arm in &pb.arms {
                let in_body = arm.legs.iter().any(|l| lane_points.get(l).is_some_and(|ps| ps.iter().any(|o| o.row > lp.head && o.row <= lp.end)));
                if arm.breaks_to == Some(lp.end) {
                    let last = arm.legs.iter().filter_map(|l| lane_points.get(l)?.iter().rfind(|o| o.row <= lp.end)).max_by_key(|o| o.row);
                    incoming.extend(last.and_then(|o| o.state.clone()));
                    arms_upd.push((arm.index, true, None));
                } else if in_body && arm.breaks_to.is_none() && lp.goes_round {
                    arms_upd.push((arm.index, false, Some(lp.end)));
                }
            }
            let Some(merged) = merge_permissions(&incoming.iter().map(|p| Permission { reference_live: None, ..p.clone() }).collect::<Vec<_>>()) else { continue };
            // (geo7d, tag M: for a branch in the body, only a merge that
            // may leave the place without its value; where every `break`
            // brings it, the after-loop line already says so.)
            if !at_head && merged.init != Init::Maybe { continue; }
            // (Why it may have none, where the paths without it agree: a
            // `break` past a move, `state_maybe`'s cause.)
            let causes: BTreeSet<Init> = incoming.iter().filter(|p| !p.has_value()).map(|p| p.init).collect();
            let cause = if at_head || causes.len() != 1 {
                None
            } else {
                EmptyCause::single(causes.contains(&Init::Moved), causes.contains(&Init::Unassigned))
            };
            if let Some(pb) = plan_branches.get_mut(&key) {
                pb.join = Some(lp.end);
                for (index, rejoins, latch) in arms_upd {
                    if let Some(a) = pb.arms.iter_mut().find(|a| a.index == index) { a.rejoins = rejoins; a.latch_row = latch; }
                }
            }
            let route = arena.route(leg_arm_list(&parent).into_iter().map(|(branch, index)| ArmId { branch, index }).collect(), &parent);
            let site = arena.site(place_ix, SiteOrigin::Control { branch: Some(key.clone()), role: "join", point: None }, route, lp.end, None, None, Vec::new());
            let points = lane_points.get_mut(&parent).expect("leg");
            let at = points.iter().position(|o| o.row >= lp.end).unwrap_or(points.len());
            points.insert(at, Observation { row: lp.end, state: Some(Permission { reference_live: after.state.as_ref().and_then(|s| s.reference_live), ..merged }), at: None, site });
            join_sites.entry(key.clone()).or_default().insert(site);
            boundaries.push(ModelBoundary { row: lp.end, leg: parent.clone(), structure: "join", branch: Some(key.clone()), changed: true, merge: true,
                looped_exit: Some(lp), merge_cause: cause, sites: vec![site], ..Default::default() });
        }
    }
    // geo7b (item 1): a branch in a loop's body that divides the place,
    // one of whose arms leaves the loop (a `break` past it, a `return`),
    // and after whose arms nothing of the body runs (the cell table has
    // no cell of the place that runs on a row between the arms' last row
    // and the loop's closing brace): its arms meet nowhere in the body.
    // An arm with no written exit goes round at the loop's closing brace,
    // its latch (D13), as a `while` test's pass arm does (geoM): its lane
    // runs there and ends with the goes-round mark (`loop_end`). (geoM's
    // rule covers only a test that is the loop's head; this one reads
    // the cells, which know the rows each path runs.)
    if tracked {
        let keys: Vec<BranchId> = plan_branches.iter().filter(|(_, b)| b.divides()).map(|(k, _)| k.clone()).collect();
        for key in keys {
            let pb = &plan_branches[&key];
            let Some(fork) = pb.fork else { continue };
            let Some(lp) = routes.loops.iter().filter(|lp| lp.goes_round && lp.head <= fork && fork < lp.end).min_by_key(|lp| lp.end - lp.head).copied() else { continue };
            let Some(last) = pb.arms.iter().filter_map(|a| a.rows.map(|r| r.1)).max() else { continue };
            // (A join on the closing brace is where the arms meet and the
            // pass goes round: drawn as it is.)
            if !pb.join.is_some_and(|j| j < lp.end) || last >= lp.end { continue; }
            if cells.cells.iter().any(|((_, r), c)| c.runs && *r > last && *r < lp.end) { continue; }
            // (The arms that leave the loop, by their rows: an arm whose
            // code is above one of theirs can't reach the join but past
            // that arm's code, which its path skips.)
            // Two arms that go on meet at the branch's join, where their path
            // is observed once more in the body before the pass goes round.
            // Without that, each jumps to the loop's head by itself.
            if crate::text_oracle::v2::enabled() && pb.arms.iter().filter(|a| !a.leaves_branch()).count() > 1
                && lane_points.get(&pb.parent).is_some_and(|ps| ps.iter().any(|o| last < o.row && o.row <= lp.end)) { continue; }
            let leaving: Vec<(usize, usize)> = pb.arms.iter().filter(|a| a.returns || a.breaks_to.is_some_and(|t| t >= lp.end)).filter_map(|a| a.rows).collect();
            if let Some(pb) = plan_branches.get_mut(&key) {
                for a in pb.arms.iter_mut().filter(|a| a.observed && a.exits.is_empty() && a.leaves.is_empty() && !a.rejoins && a.latch_row.is_none()
                    && a.rows.is_some_and(|(_, hi)| leaving.iter().any(|(lo, _)| *lo > hi))) {
                    if debug().lane { eprintln!("RV3_LATCH {name} branch {key} arm {} latch {}", a.index, lp.end); }
                    a.latch_row = Some(lp.end);
                }
            }
        }
    }
    // lfQ: an empty `loop {}` nothing leaves has no code, so no row of
    // it is observed. A place whose last observation is on the code row
    // just before it, still holding its value (no end, move or drop of
    // its own there), stays in scope while the loop keeps running: its
    // line runs on to the loop's closing brace, where the loop_end
    // boundary below says so.
    if tracked {
        for lp in routes.loops.iter().filter(|lp| lp.empty && !lp.ends && !lp.returns && lp.goes_round) {
            let Some((leg, last)) = lane_points.iter().filter_map(|(leg, ps)| Some((leg.clone(), ps.last()?.clone()))).max_by_key(|(_, o)| o.row) else { continue };
            if last.row >= lp.head || (last.row + 1..lp.head).any(|r| table.run_line(function, r)) { continue; }
            if !last.state.as_ref().is_some_and(|st| st.init == Init::Own) { continue; }
            let ends_here = boundaries.iter().any(|b| b.row == last.row && b.effects.iter()
                .any(|e| matches!(e, EffectKind::ScopeEnd | EffectKind::StorageDead | EffectKind::Drop | EffectKind::Move | EffectKind::TempDrop)));
            if ends_here { continue; }
            let route = arena.route(leg_arm_list(&leg).into_iter().map(|(branch, index)| ArmId { branch, index }).collect(), &leg);
            let site = arena.site(place_ix, SiteOrigin::Control { branch: None, role: "loop_end", point: None }, route, lp.end, None, None, Vec::new());
            arena.edge(last.site, site, FlowRole::Derived, false);
            if let Some(points) = lane_points.get_mut(&leg) {
                points.push(Observation { row: lp.end, state: last.state.clone(), at: None, site });
            }
        }
    }
    // geoM (M1): an arm of a branch that divides the place, entered by
    // several edges that leave the place in different states (a
    // let-chain's `else`, entered from each test that fails): an entry
    // join on its first row, in the state merged from all of them; its
    // lane starts there, from that join's mark.
    if tracked {
        for (key, pb) in plan_branches.iter().filter(|(_, b)| b.divides()) {
            for arm in &pb.arms {
                let Some((first, _)) = arm.rows else { continue };
                // (The arm's entry edges, `ArmEntry` samples, on every
                // path into it: from each test that fails, a guard's
                // failure included; the join is on the arm's own leg.)
                let entry_samples: Vec<_> = samples.iter().filter(|s| matches!(s.boundary, LegBoundary::ArmEntry(a)
                        if branch_key(a.branch) == *key && a.index == arm.index)).collect();
                let entry_points: Vec<SegmentPoint> = entry_samples.iter().map(|s| s.output).collect();
                let entering: Vec<Permission> = entry_samples.into_iter()
                    .filter_map(|s| table.row_plan_cell(function, column, s.output).map(|c| Drawn::of(c.cell).permission())).collect();
                let own_leg = arm.legs.iter().filter(|l| leg_arm_list(l).last() == Some(&(key.clone(), arm.index)) && lane_points.contains_key(*l))
                    .min_by_key(|l| leg_arm_list(l).len()).cloned();
                for leg in own_leg.iter() {
                    let Some(points) = lane_points.get(leg) else { continue };
                    let distinct = entering.iter().any(|p| (p.init, p.partial, p.shared, p.mutable) != (entering[0].init, entering[0].partial, entering[0].shared, entering[0].mutable));
                    // (A guarded `match`'s later arm, where a loan the
                    // arm's own code doesn't take, absent where the
                    // branch is entered and on the arm's first row, holds
                    // further down with nothing taking it in between: the
                    // borrow checker's path from an earlier arm's failed
                    // guard brings it, its imaginary edge, an entry too.)
                    let mut entering = entering.clone();
                    let mut imaginary = false;
                    if (entering.len() < 2 || !distinct) && routes.guarded.contains(key) && arm.index > 0 {
                        let first_state = points.iter().filter(|o| o.row >= first).find_map(|o| o.state.clone());
                        let fork_cell = pb.fork_cell.clone();
                        let gains = |p: &Permission, q: &Permission| p.shared && !q.shared || p.mutable && !q.mutable;
                        if let Some(fs) = first_state.filter(|fs| fork_cell.as_ref().is_none_or(|fc| !gains(fs, fc))) {
                            let later = points.iter().filter(|o| o.row > first).find(|o| o.state.as_ref().is_some_and(|s| gains(s, &fs)));
                            let borrowed = |row: usize| boundaries.iter().any(|b| b.leg == *leg && b.row >= first && b.row <= row && b.effects.contains(&EffectKind::Borrow));
                            // (Where the later state gains a loan over the fork's too:
                            // the borrow checker's imaginary way in from the earlier
                            // guard brings it even then; `match_guard_assigns_ref_603`.)
                            if let Some(ls) = later.filter(|o| !borrowed(o.row))
                                .and_then(|o| o.state.clone()).filter(|ls| (ls.init, ls.partial) == (fs.init, fs.partial)) {
                                entering = vec![fs, ls];
                                imaginary = true;
                            }
                        }
                    }
                    let distinct = entering.iter().any(|p| (p.init, p.partial, p.shared, p.mutable) != (entering[0].init, entering[0].partial, entering[0].shared, entering[0].mutable));
                    if entering.len() < 2 || !distinct || !entering.iter().any(Permission::has_value) { continue; }
                    let Some(merged) = merge_permissions(&entering.iter().map(|p| Permission { reference_live: None, ..p.clone() }).collect::<Vec<_>>()) else { continue };
                    // (Only where a line goes on from it: a merged state
                    // with no value has nothing to draw on the arm.)
                    if !merged.has_value() || merged.init == Init::Maybe && !points.iter().any(|o| o.row >= first && o.state.as_ref().is_some_and(live_value)) { continue; }
                    // (After the row's own points, unless an effect of the
                    // arm's is on it: the join comes before that.)
                    let effect_there = boundaries.iter().any(|b| b.leg == *leg && b.row == first && !b.effects.is_empty());
                    let at = if effect_there { points.iter().position(|o| o.row >= first) } else { points.iter().position(|o| o.row > first) }.unwrap_or(points.len());
                    let route = arena.route(leg_arm_list(leg).into_iter().map(|(branch, index)| ArmId { branch, index }).collect(), leg);
                    let site = arena.site(place_ix, SiteOrigin::Control { branch: Some(key.clone()), role: "entry_join", point: None }, route, first, None, None, Vec::new());
                    let next_live = points.get(at).and_then(|o| o.state.as_ref()).map(|s| s.reference_live);
                    let fork = pb.fork;
                    let points = lane_points.get_mut(leg).expect("leg");
                    points.insert(at, Observation { row: first, state: Some(Permission { reference_live: next_live.flatten(), ..merged }), at: None, site });
                    // (The lane starts at its entry join: the paths into
                    // the arm before it run on another arm's rows, a guard
                    // that fails, and are drawn there.)
                    points.retain(|o| !fork.is_some_and(|f| f < o.row && o.row < first));
                    let (moved, unassigned) = (entering.iter().any(|p| p.init == Init::Moved), entering.iter().any(|p| p.init == Init::Unassigned));
                    let merge_cause = EmptyCause::single(moved, unassigned);
                    boundaries.push(ModelBoundary { row: first, leg: leg.clone(), structure: "join", changed: true, merge: true, entry: true, imaginary,
                        entering: if imaginary { Vec::new() } else { entry_points.clone() }, merge_cause, sites: vec![site], ..Default::default() });
                }
            }
        }
    }

    BranchPlanOutput { cells, plan_branches, cover, arm_real }
}

/// Stage 7 of `BodyModel::place`: computes `never_rows`/`run_rows`, marks dead
/// observations, applies `#2029` emptied-temporary trimming, runs `lane_plan`,
/// folds unanchored exit forks (geo7a2/D48), and marks join-row cleanups
/// (`after_join`, geoR/M2).
fn plan_and_adjust_lanes(
    p: &PlaceCtx<'_>,
    st: &mut PlaceState,
    lane_points: &mut BTreeMap<Leg, Vec<Observation>>,
    plan_branches: &mut BTreeMap<BranchId, PlaceBranch>,
) -> (BTreeMap<Leg, PlaceLane>, BTreeSet<usize>) {
    let i = p.input;
    let (name, table, function, dominates, routes, emptied) = (
        i.name, i.table, i.function, i.dominates, i.routes, i.emptied,
    );
    let PlaceState {
        boundaries, carried, join_sites, exit_sites, after_loop_sites, site_loans,
        merge_sites, dead_sites, ..
    } = st;
    if debug().lane { eprintln!("RV3_LANE_PLACE {name} {} body {}", function.line, function.body.index.as_u32()); }
    // (D15: the rows whose code never runs, `BodyFacts::dead_lines`,
    // and those with code that runs.)
    let span = lane_points.values().flatten().map(|o| o.row).min().zip(lane_points.values().flatten().map(|o| o.row).max());
    let never_rows: BTreeSet<usize> = span.map(|(lo, hi)| (lo..=hi).filter(|&row| table.dead_line(function, row)).collect()).unwrap_or_default();
    let run_rows: BTreeSet<usize> = span.map(|(lo, hi)| (lo..=hi).filter(|&row| table.run_line(function, row)).collect()).unwrap_or_default();
    // geoX (M3, rule 3): a loan's end in the cleanup on a leg where the
    // place has no cell at all (a loop body's local, past the loop's
    // `break`s, whose closing brace runs only as their way out: a loop
    // whose every path leaves before its latch) ends nothing of the
    // place's there: its own exit marks state its end.
    boundaries.retain(|b| !(b.structure == "cleanup" && !b.effects.is_empty() && b.effects.iter().all(|e| *e == EffectKind::BorrowEnd)
        && lane_points.get(&b.leg).is_some_and(|ps| ps.iter().filter(|o| o.row <= b.row).all(|o| o.state.is_none())
            && ps.iter().any(|o| o.row > b.row) && ps.iter().filter(|o| o.row > b.row).take(1).all(|o| o.state.is_none()))));
    // geoX (M3): an observation on a row none of whose code runs (a join
    // only a checked arm reaches) is the checked path's: no runtime run
    // starts or ends there (D15). (On a row with code that runs, the
    // row is the runtime path's, G1.)
    for o in lane_points.values().flatten() {
        if never_rows.contains(&o.row) { dead_sites.insert(o.site); }
    }
    // #2029 (bk1 W6 for a compiler temporary): a move out of it that
    // leaves nothing in it that needs drop (`TempMove::after` is Empty:
    // `if let Ok(s) = make_res()` takes the `Ok` payload, all the
    // `Result` held that needs drop) ends its line at the move. On that
    // path the temporary holds nothing usable (it has no name) and
    // nothing to drop: drop elaboration drops nothing of it there, so its
    // scope end has no fact and no mark. Its partly-moved state at a
    // point every path to which runs that move (MIR dominance), while
    // nothing borrows it, is drawn as moved, on every leg (the arms of a
    // branch nested after the move too): no stroke runs past the move's
    // dot to a row with no mark. (Not past a making of the temporary
    // after the move: a loop's next pass holds a new value.)
    if !emptied.0.is_empty() {
        let (moves, made) = emptied;
        let before = |a: rustc_middle::mir::Location, b: rustc_middle::mir::Location|
            if a.block == b.block { a.statement_index <= b.statement_index } else { dominates(a.block, b.block) };
        // (A point every path to which runs such a move, and no making
        // of the temporary after it.)
        let empty_at = |at: rustc_middle::mir::Location| moves.iter().any(|&m| before(m, at)
            && !made.iter().any(|&c| c != m && before(m, c) && before(c, at)));
        // (Per leg. Not on a leg that shares its lane with a path that
        // still holds the value further down: a sibling arm of a branch
        // that doesn't divide the place, drawn on the same lane, whose
        // path holds the temporary on a row below the move,
        // `n > 0 && let Ok(u) = res()`'s `else` path, a `while let`'s
        // exit. The lane is that path's there, and its drop's mark is
        // reached by it.)
        // (Two legs share a lane where every branch they part at, an arm
        // one takes and the other doesn't, leaves the place undivided.)
        let shares_lane = |a: &Leg, b: &Leg| {
            let (la, lb) = (leg_arm_list(a), leg_arm_list(b));
            let differ: Vec<&BranchId> = la.iter().filter(|x| !lb.contains(x)).chain(lb.iter().filter(|x| !la.contains(x))).map(|(k, _)| k).collect();
            !differ.is_empty() && differ.iter().all(|k| plan_branches.get(*k).is_some_and(|pb| !pb.divides()))
        };
        // (Each leg's points so emptied; a path still holds the value
        // where it has a value that isn't one of them.)
        let hits: BTreeMap<Leg, BTreeSet<usize>> = lane_points.iter().map(|(leg, ps)| (leg.clone(), ps.iter().enumerate()
            .filter(|(_, o)| o.state.as_ref().is_some_and(|s| s.init == Init::Partly && !s.shared && !s.mutable) && o.at.is_some_and(empty_at))
            .map(|(i, _)| i).collect())).collect();
        let holds = |leg: &Leg, from: usize, by_row: bool| lane_points[leg].iter().enumerate()
            .any(|(i, o)| (if by_row { o.row > from } else { i > from }) && !hits[leg].contains(&i)
                && o.state.as_ref().is_some_and(Permission::has_value));
        let mut emptied_legs = Vec::new();
        for (leg, mine) in &hits {
            let Some(&first) = mine.first() else { continue };
            let lo = lane_points[leg][first].row;
            // (Nor on a leg that holds a value again further on without
            // the temporary being made anew: another path drawn as this
            // leg, `while let Ok(s) = make_res()`'s exit, still holds it.)
            if holds(leg, first, false) || hits.keys().any(|other| other != leg && shares_lane(leg, other) && holds(other, lo, true)) { continue; }
            emptied_legs.push(leg.clone());
        }
        for leg in emptied_legs {
            let points = lane_points.get_mut(&leg).expect("leg");
            for &i in &hits[&leg] {
                if let Some(s) = points[i].state.as_mut() { s.init = Init::Moved; }
            }
        }
    }
    // (What MIR runs after an arm's `break` or `continue`, before the edge
    // it leaves by, can have the row of the arm's start: the `if`'s own
    // span. The state the exit left there is no way into the exit's row.)
    for (leg, points) in lane_points.iter_mut() {
        let exits = leg_arm_list(leg).last().and_then(|(k, index)| plan_branches.get(k)?.arms.iter().find(|a| a.index == *index))
            .filter(|a| a.leaves_branch()).map(|a| a.exits.clone()).unwrap_or_default();
        let left: Vec<_> = points.iter().filter(|o| exits.contains(&o.row)).filter_map(|o| Some((o.row, o.at?, o.state.clone()))).collect();
        points.retain(|o| !o.at.is_some_and(|at| left.iter().any(|(row, exit, state)| *row > o.row && *state != o.state
            && (exit.block == at.block && exit.statement_index < at.statement_index || exit.block != at.block && dominates(exit.block, at.block)))));
    }
    // (A place declared inside what the `break` leaves, or a `for` loop's
    // own iterator, is dropped there: nothing of it goes on.)
    let past = |o: &Observation, end: usize| {
        let inside = |span: rustc_span::Span| i.locals.iter().all(|l| routes.decl_spans.get(l).is_some_and(|d| span.contains(*d)));
        !routes.loops.iter().any(|lp| lp.end == end && lp.head <= o.row && inside(lp.span))
            && !routes.left_by_break.iter().any(|(span, row)| *row == end && inside(*span))
    };
    // (Its drop there may be one that several paths share, drawn once. So may
    // the end of a value with nothing to drop.)
    let dropped_at = |o: &Observation, end: usize| boundaries.iter()
        .find(|b| b.row == end && (b.effects.contains(&EffectKind::Drop) && b.drops.iter().any(|d| d.route != DropRoute::Unwind)
            || b.drops.is_empty() && b.effects.iter().any(|e| matches!(e, EffectKind::ScopeEnd | EffectKind::StorageDead)))
            && o.at.zip(b.at).is_some_and(|(from, to)| if from.block == to.block { from.statement_index <= to.statement_index } else { dominates(from.block, to.block) }))
        .and_then(|b| b.sites.first().copied());
    let mut lanes = lane_plan(lane_points, join_sites, exit_sites, after_loop_sites, dead_sites, &never_rows, &run_rows, plan_branches, boundaries, carried, &routes.loop_body, &routes.loops, &routes.diverging.iter().map(|d| d.0).collect(), merge_sites, site_loans, &past, &dropped_at, &routes.while_tests);
    // The final join or break target *inside* a match arm can be
    // the very same MIR location as the join of the entire match.
    // The parent lane uses the joined snapshot. An incoming lane
    // ending there still carries its own exit cell. For example a move
    // in Some(x) must not empty the None lane at a nested if's join.
    // Keep the original endpoints. Replacing the observation earlier
    // would coalesce away the two incoming edges witnessing this state.
    for (leg, lane) in &mut lanes {
        let Some(points) = lane_points.get(leg) else { continue };
        let Some((key, index)) = leg.0.last() else { continue };
        let Some(branch) = plan_branches.get(key).filter(|b| b.divides()) else { continue };
        let exit = branch.arms.iter().find(|a| a.index == *index).and_then(|a| a.exit.as_ref());
        let Some(at) = st.branches.iter().find(|(b, _)| branch_key(*b) == *key)
            .and_then(|(b, _)| (i.joins_at)(*b)) else { continue };
        for obs in points.iter().filter(|o| o.at.is_some_and(|p| p.block == at.block)
            && (join_sites.values().any(|sites| sites.contains(&o.site))
                || st.seam_tags.iter().any(|(l, r, why)| l == leg && *r == o.row && *why == "break_target"))) {
            let arrival = if let Some(state) = exit.filter(|_| obs.at == Some(at)) {
                state.clone()
            } else if let Some(call) = obs.at.and_then(|to| routes.call_arrivals.get(&(leg.clone(), to))) {
                // The arm has no explicit exit. Keep the observation
                // (and hence the final stroke), but take its state
                // from the return edge, never the joined block.
                if call.ended.iter().any(|l| i.locals.contains(l)) { continue; }
                let Some(cell) = table.row_plan_cell(function, i.column, call.point) else { continue };
                Drawn::of(cell.cell).permission()
            } else {
                continue;
            };
            if arrival.init != Init::Own || arrival.partial { continue; }
            for span in lane.spans.iter_mut().filter(|s| s.leg == *leg && s.sites.from == Some(obs.site)
                && s.sites.through.is_empty() && !s.jump && matches!(s.sites.rules.as_slice(), ["merge"] | ["exit"])) {
                if matches!(span.state.init, Init::Maybe | Init::Partly) && obs.state.as_ref() == Some(&span.state) {
                    span.state = arrival.clone();
                }
            }
        }
    }
    // geo7a2 (D48): no exit fork where the lane its stub would leave
    // has no stroke going on past the exit's row (a `?` in a `while let` body whose
    // path the model draws on the lane the loop's test divides): a stub
    // from no line. Its plan is the one it had (`base_why`, its own
    // fork row).
    {
        let ends_something = |row: usize| boundaries.iter().any(|b| b.row == row && (b.effects.contains(&EffectKind::Move)
            || b.effects.iter().any(|e| matches!(e, EffectKind::Drop | EffectKind::TempDrop))
                && b.drops.iter().any(|d| d.how != DropHow::NothingToDrop && d.route != DropRoute::Unwind)));
        // (One with a field left, `(word, size)` with only `word` moved, has.)
        let emptied = |pb: &PlaceBranch, r: usize, state: &Permission| !crate::text_oracle::v2::enabled() || !lane_points.iter()
            .filter(|(leg, _)| leg.starts_with(&pb.parent)).flat_map(|(_, ps)| ps)
            .filter(|o| o.row >= r && o.state.as_ref() == Some(state)).filter_map(|o| table.row_plan_cell(function, i.column, SegmentPoint::Before(o.at?)))
            .any(|seen| seen.cell.is_ok_and(|cell| !table.emptied_by_fields(function, &cell.place, &|p| seen.related(p))));
        let goes_on = |lanes: &BTreeMap<Leg, PlaceLane>, pb: &PlaceBranch, r: usize| pb.lane.as_ref().and_then(|lane| lanes.get(lane)).is_some_and(|l| l.spans.iter()
            .any(|sp| !sp.jump && sp.from <= r && r < sp.to && live_value(&sp.state)
                // (Nor a stub from a line in a partly moved state
                // that the exit ends with nothing dropped: a struct
                // whose fields have all been moved out has no line
                // drawn there.)
                && !(sp.state.partial && !ends_something(r) && emptied(pb, r, &sp.state))));
        // (geo9: per stub, on its own row, `PlaceArm::stub_row`: a stub with
        // no line to leave there is dropped, its exit's marks on the lane
        // its path is drawn on; a branch left with no stub is no fork.)
        let mut lone: Vec<(BranchId, usize)> = Vec::new();
        for (key, pb) in plan_branches.iter().filter(|(_, pb)| pb.why == cells::EXIT_FORK) {
            let stubs: Vec<&PlaceArm> = pb.arms.iter().filter(|a| a.exit_stub).collect();
            if stubs.len() < 2 { continue; }
            for a in stubs.iter().filter(|a| a.stub_row.is_some_and(|r| !goes_on(&lanes, pb, r))) { lone.push((key.clone(), a.index)); }
            if lone.iter().filter(|(k, _)| k == key).count() == stubs.len() { lone.retain(|(k, _)| k != key); }
        }
        for (key, index) in lone {
            lanes.retain(|_, l| !l.arm.as_ref().is_some_and(|a| a.branch == key && a.index == index));
            let Some(pb) = plan_branches.get_mut(&key) else { continue };
            if let Some(a) = pb.arms.iter_mut().find(|a| a.index == index) { a.exit_stub = false; a.stub_row = None; }
            pb.fork = pb.arms.iter().filter_map(|a| a.stub_row).min().or(pb.fork);
        }
        let folded: Vec<BranchId> = plan_branches.iter().filter(|(_, pb)| cells::stub_fork(pb.why) && pb.fork.is_some_and(|r|
            !goes_on(&lanes, pb, pb.arms.iter().filter(|a| a.exit_stub).filter_map(|a| a.stub_row).min().unwrap_or(r))))
            .map(|(key, _)| key.clone()).collect();
        for key in folded {
            lanes.retain(|_, l| !l.arm.as_ref().is_some_and(|a| a.branch == key));
            if let Some(pb) = plan_branches.get_mut(&key) {
                pb.forks = false;
                pb.why = pb.base_why;
                pb.fork = pb.split;
                pb.lane = None;
                for arm in &mut pb.arms { arm.exit_stub = false; arm.stub_row = None; }
            }
        }
    }
    // geoR (M2): a place's own end in the cleanup on the join row of a
    // branch that divides it, on an arm that goes on into the join, when
    // the place has a value on the leg the branch leaves at its fork: the
    // cleanup runs after the arms meet (the place outlives the arms), so
    // the join precedes it in the band (its mark is the join's).
    // (Also one on the leg the branch leaves, on that row: stated after
    // the join's clause in the join's dot.)
    let held_at_fork = |pb: &PlaceBranch| pb.fork.is_some_and(|f| lane_points.get(&pb.parent)
        .is_some_and(|ps| ps.iter().any(|o| o.row <= f && o.state.as_ref().is_some_and(Permission::has_value))));
    for b in boundaries.iter_mut().filter(|b| b.structure == "cleanup" && painted(b, &plan_branches)
        && b.effects.iter().all(|e| matches!(e, EffectKind::Drop | EffectKind::ScopeEnd | EffectKind::StorageDead | EffectKind::TempDrop))) {
        // (The outermost such branch's: the lane it leaves.)
        b.after_join = leg_arm_list(&b.leg).iter().find(|(key, index)| plan_branches.get(key).is_some_and(|pb| pb.divides() && pb.join == Some(b.row)
            && pb.arms.iter().any(|a| a.index == *index && !a.leaves_branch()) && held_at_fork(pb)))
            .and_then(|(key, _)| plan_branches.get(key)?.lane.clone())
            .or_else(|| plan_branches.values().any(|pb| pb.divides() && pb.join == Some(b.row) && pb.parent == b.leg && held_at_fork(pb))
                .then(|| lane_of(&plan_branches, &b.leg, b.row, true)));
    }

    (lanes, never_rows)
}

/// Stage 8 of `BodyModel::place`: synthesizes break-jump and loop-exit marks
/// (geoM), seam merge boundaries, `cond_falls` guard-fail marks (lfQ/D44),
/// diverging-call stops, and loop-end latch boundaries from `lanes` and `st`.
fn synthesize_lane_boundaries(
    p: &PlaceCtx<'_>,
    st: &mut PlaceState,
    tracked: bool,
    lane_points: &BTreeMap<Leg, Vec<Observation>>,
    plan_branches: &BTreeMap<BranchId, PlaceBranch>,
    lanes: &BTreeMap<Leg, PlaceLane>,
    arena: &mut SiteArena,
) {
    let i = p.input;
    let (name, column, locals, samples, table, function, routes) = (
        i.name, i.column, i.locals, i.samples, i.table, i.function, i.routes,
    );
    let place_ix = p.place_ix;
    let PlaceState {
        boundaries, cell_after, after_loop_sites, merge_sites, merge_causes,
        seam_tags, loop_heads_at, ..
    } = st;
    // geoM (M1): a `break`'s jump to a break target that is a join of its
    // own: a mark where the path leaves (the `break`, stating what it
    // carries on), and the join's mark where it arrives (the merged
    // state), unless one is there already.
    for (lane, l) in lanes.iter().filter(|_| tracked) {
        for sp in l.spans.iter().filter(|sp| sp.jump && (sp.sites.rules == ["break"] || sp.sites.rules == ["loop_exit"] || sp.sites.rules == ["break_port"])) {
            let on_lane = |b: &ModelBoundary, row: usize| b.row == row && (b.selection.is_dot() || !b.effects.is_empty() || b.changed
                || matches!(b.structure, "break_jump" | "join")) && lane_of(&plan_branches, &b.leg, b.row, true) == *lane;
            let route = arena.route(leg_arm_list(&sp.leg).into_iter().map(|(branch, index)| ArmId { branch, index }).collect(), &sp.leg);
            if !boundaries.iter().any(|b| on_lane(b, sp.from) && b.structure == "break_jump") {
                let site = arena.derived(place_ix, "break_jump", sp.sites.from, route, sp.from);
                let looped = routes.loops.iter().find(|lp| lp.end == sp.to && lp.head <= sp.from).copied().filter(|_| sp.sites.rules == ["loop_exit"] || sp.sites.rules == ["break_port"]);
                boundaries.push(ModelBoundary { row: sp.from, leg: sp.leg.clone(), structure: "break_jump", changed: true,
                    jumps_to: Some(sp.to), looped, sites: vec![site], ..Default::default() });
            }
            // (A `break` that arrives on another lane, at a loop's or
            // block's end with no mark of its own there: the join's mark,
            // in the state the paths merge to.)
            let onto = lane_of(&plan_branches, &sp.leg, sp.to, true);
            // (Not into the join of a loop's own test, which has its mark.)
            let tested = leg_arm_list(lane).iter().any(|(k, _)| plan_branches.get(k).is_some_and(|b| b.divides() && b.join == Some(sp.to)));
            if crate::text_oracle::v2::enabled() && sp.sites.rules == ["break_port"] && onto != *lane && !tested
                && !boundaries.iter().any(|b| b.row == sp.to && painted(b, &plan_branches) && lane_of(&plan_branches, &b.leg, b.row, true) == onto) {
                let site = arena.derived(place_ix, "break_join", sp.sites.to, route, sp.to);
                let looped = routes.loops.iter().find(|lp| lp.end == sp.to && lp.head <= sp.from).copied();
                let point = sp.sites.to.and_then(|s| arena.point(s));
                boundaries.push(ModelBoundary { row: sp.to, leg: onto, structure: "join", changed: true, merge: true,
                    looped_exit: looped, point, sites: vec![site], ..Default::default() });
            }
            // (A loop's exit row: the join where its exits meet.)
            // (Not where every exit keeps the whole value: the loop's
            // exit mark, `loop_exit`, states that.)
            let next = l.spans.iter().find(|n| !n.jump && n.from == sp.to);
            let kept = next.is_some_and(|n| n.state.init == Init::Own && !n.state.partial);
            if sp.sites.rules == ["loop_exit"] && kept && !boundaries.iter().any(|b| on_lane(b, sp.to) && (b.changed || b.structure == "loop_exit")) {
                if let (Some(n), Some(lp)) = (next, routes.loops.iter().find(|lp| lp.end == sp.to && lp.head <= sp.from)) {
                    let site = arena.derived(place_ix, "loop_exit", sp.sites.to, route, sp.to);
                    boundaries.push(ModelBoundary { row: sp.to, leg: n.leg.clone(), structure: "loop_exit", changed: true, looped: Some(*lp), sites: vec![site], ..Default::default() });
                }
            }
            if sp.sites.rules == ["loop_exit"] && !kept && !boundaries.iter().any(|b| on_lane(b, sp.to) && b.structure == "join" && b.changed) {
                let site = arena.derived(place_ix, "loop_exit_join", sp.sites.to, route, sp.to);
                let looped = routes.loops.iter().find(|lp| lp.end == sp.to && lp.head <= sp.from).copied();
                // (Its cell: the trunk's first observation past the loop,
                // where the exits' merged state is the table's.)
                let point = sp.sites.to.and_then(|s| arena.point(s));
                boundaries.push(ModelBoundary { row: sp.to, leg: sp.leg.clone(), structure: "join", changed: true, merge: true,
                    looped_exit: looped, point, sites: vec![site], ..Default::default() });
            }
        }
    }
    // (Each break target that is a join of its own and that a line
    // starts from, or a `break`'s jump ends at: the join's mark.)
    for (target_leg, ps) in lane_points.iter().filter(|_| tracked) {
        for o in ps.iter().filter(|o| merge_sites.contains(&o.site)) {
            let lane = lane_of(&plan_branches, target_leg, o.row, true);
            let Some(l) = lanes.get(&lane) else { continue };
            if !l.spans.iter().any(|sp| sp.from == o.row && !sp.jump || sp.jump && sp.to == o.row && sp.sites.to == Some(o.site)) { continue; }
            // (A storage boundary with nothing to state draws no dot:
            // geoR's `painted`.)
            if boundaries.iter().any(|b| b.row == o.row && (b.structure == "join" || b.selection.is_dot() && painted(b, &plan_branches)) && lane_of(&plan_branches, &b.leg, b.row, true) == lane) { continue; }
            let point = arena.point(o.site);
            let cref = point.map(CellRef::Point).or_else(|| cell_after.get(&(target_leg.clone(), o.row)).copied());
            let route = arena.route(leg_arm_list(target_leg).into_iter().map(|(branch, index)| ArmId { branch, index }).collect(), target_leg);
            let site = arena.site(place_ix, SiteOrigin::Control { branch: None, role: "merge", point }, route, o.row, cref, cref, Vec::new());
            arena.edge(o.site, site, FlowRole::Derived, false);
            boundaries.push(ModelBoundary { row: o.row, leg: target_leg.clone(), structure: "join", changed: true, point, merge: true,
                merge_cause: merge_causes.get(&o.site).copied(), sites: vec![site], ..Default::default() });
        }
    }
    // A lane whose line starts, or goes on in a state that may have no
    // value (or only part of it), on a seam with no boundary of its own
    // (where paths with different states meet: an or-pattern's
    // alternatives, a loop's exits, a branch the place isn't divided at):
    // a merge boundary there, with the merged cell.
    for (lane, l) in lanes.iter().filter(|_| tracked) {
        for (i, sp) in l.spans.iter().enumerate() {
            // (A line that starts holding its value on a loop's last
            // line, where the loop's exits meet, or one that a `break`'s
            // edge carries past it: a loop exit of its own.)
            let starts = sp.arrival == Arrival::Seam && !(i > 0 && l.spans[i - 1].to == sp.from);
            let broken = |lp: &&LoopSpan| sp.sites.rules == ["break"] && lp.head <= sp.from && sp.from < lp.end && lp.end <= sp.to;
            // (sp4, C1189: only a line whose path runs the loop: one of its
            // leg's points, or of a leg its path goes on from or into, is
            // inside it. The `_` arm's line beside `0 => loop { break d; }`
            // starts on that loop's last row without having been in it.)
            let mine = leg_arm_list(&sp.leg);
            let related = |l: &Leg| { let theirs = leg_arm_list(l); theirs.iter().all(|a| mine.contains(a)) || mine.iter().all(|a| theirs.contains(a)) };
            let ran = |lp: &LoopSpan| lane_points.iter().filter(|(l, _)| related(l)).flat_map(|(_, ps)| ps).any(|o| lp.head <= o.row && o.row < lp.end);
            let exit = routes.loops.iter().filter(|lp| lp.ends && (lp.end == sp.from && starts || broken(lp)) && ran(lp)).last();
            if let Some(lp) = exit.filter(|_| sp.state.init == Init::Own && !sp.state.partial) {
                let at = if broken(&lp) { lp.end } else { sp.from };
                let marked = boundaries.iter().any(|b| b.row == at && (b.selection.is_dot() || !b.effects.is_empty() || b.changed)
                    && lane_of(&plan_branches, &b.leg, b.row, true) == *lane || b.row == at && b.structure == "loop_exit");
                if !marked {
                    // (Its site: the lane's run's first site, the seam,
                    // or the `break`'s edge it is on.)
                    let route = arena.route(leg_arm_list(&sp.leg).into_iter().map(|(branch, index)| ArmId { branch, index }).collect(), &sp.leg);
                    let site = arena.site(place_ix, SiteOrigin::Control { branch: None, role: "loop_exit", point: lp.head_at.map(SegmentPoint::Before) },
                        route, at, None, None, Vec::new());
                    if let Some(from) = sp.sites.from { arena.edge(from, site, FlowRole::Derived, false); }
                    boundaries.push(ModelBoundary { row: at, leg: sp.leg.clone(), structure: "loop_exit", changed: true, looped: Some(*lp), sites: vec![site], ..Default::default() });
                }
                continue;
            }
            // (Or a line that goes on from a loop's closing row in another
            // state than the pass drawn up to it: a nested loop's exits
            // meet there, the pass goes round, and the line past the
            // loop is the merged state, D13.)
            // (#2020: or a line whose state is first read after the
            // loop's exit, on its closing row, `Routes::after_loop`: a
            // loop every pass of which leaves by a `break` has no pass
            // drawn up to the brace.)
            let exit_row = routes.loops.iter().any(|lp| lp.ends && lp.end == sp.from)
                && (i > 0 && l.spans[i - 1].to == sp.from && !l.spans[i - 1].jump
                    || sp.sites.from.is_some_and(|s| after_loop_sites.contains(&s)));
            if sp.arrival != Arrival::Seam && !exit_row || !matches!(sp.state.init, Init::Maybe | Init::Partly) && !sp.state.partial { continue; }
            // (D15: where a jump over rows that never run comes back, the
            // path that runs meets the checked one: the join's mark
            // states the merge.)
            let prev = i.checked_sub(1).map(|j| &l.spans[j]).filter(|p| p.to == sp.from && !p.jump);
            if prev.is_some_and(|p| (p.state.init, p.state.partial) == (sp.state.init, sp.state.partial)) { continue; }
            let marked = boundaries.iter().any(|b| b.row == sp.from && (b.selection.is_dot() || !b.effects.is_empty() || b.changed)
                && lane_of(&plan_branches, &b.leg, b.row, true) == *lane);
            if marked { continue; }
            // (The cell the merged state is read from: the row's last
            // observation on the leg, or the point where the merged
            // state arrives, a break target's or a join's.)
            let same = |p: &Permission| (p.init, p.partial) == (sp.state.init, sp.state.partial);
            let arrives = lane_points.get(&sp.leg).and_then(|ps| ps.iter()
                .filter(|o| o.row == sp.from && o.state.as_ref().is_some_and(same)).filter_map(|o| o.at).last());
            // (A run the lane plan starts at a merge, `merge`: the merged
            // state is read at the merge's own site, the leg's next point.)
            // (Likewise a loop's exit row, read at the run's own first
            // site: the edge out of the loop the merged state arrives by.)
            let merge_point = (sp.sites.rules.contains(&"merge") || exit_row).then(|| sp.sites.from.and_then(|s| arena.point(s))).flatten()
                .filter(|p| table.row_plan_cell(function, column, *p).is_some_and(|c| same(&Drawn::of(c.cell).permission())));
            let (point, branch) = match cell_after.get(&(sp.leg.clone(), sp.from)) {
                _ if merge_point.is_some() => (merge_point, None),
                Some(CellRef::Join(b)) => (None, Some(branch_key(*b))),
                Some(CellRef::Point(p)) if table.row_plan_cell(function, column, *p).is_some_and(|c| same(&Drawn::of(c.cell).permission())) => (Some(*p), None),
                _ => match arrives.map(SegmentPoint::Before).filter(|p| table.row_plan_cell(function, column, *p).is_some_and(|c| same(&Drawn::of(c.cell).permission()))) {
                    Some(p) => (Some(p), None),
                    None => continue,
                },
            };
            let looped = loop_heads_at.iter().find(|(l, r, _)| *l == sp.leg && *r == sp.from).map(|(_, _, lp)| *lp);
            let route = arena.route(leg_arm_list(&sp.leg).into_iter().map(|(branch, index)| ArmId { branch, index }).collect(), &sp.leg);
            let cref = point.map(CellRef::Point).or_else(|| cell_after.get(&(sp.leg.clone(), sp.from)).copied());
            let site = arena.site(place_ix, SiteOrigin::Control { branch: branch.clone(), role: "merge", point }, route, sp.from, cref, cref, Vec::new());
            if let Some(from) = sp.sites.from { arena.edge(from, site, FlowRole::Derived, false); }
            // (At a loop's exit row, that loop is where the exits meet.)
            let looped_exit = exit_row.then(|| routes.loops.iter().filter(|lp| lp.ends && lp.end == sp.from).min_by_key(|lp| lp.end - lp.head).copied()).flatten()
                .filter(|_| sp.arrival != Arrival::Seam || branch.is_none());
            boundaries.push(ModelBoundary { row: sp.from, leg: sp.leg.clone(), structure: "join", changed: true, point, branch, looped, looped_exit, sites: vec![site], ..Default::default() });
        }
    }
    // lfQ (D44), D82.3: a test that moves, lends or gives a reference a
    // new referent and then turns out false (a match guard, an `if`'s or a
    // `while`'s condition) sends control on with that effect done: where
    // the false path goes on (the next arm, the `else`, past the `if` or
    // the loop), the place's mark on that row and lane says why the place
    // holds what it holds there. A mark of its own there when the place
    // has none on that row and lane.
    for fall in &routes.cond_falls {
        let row = fall.fail_row;
        let mut uses: Vec<(bool, Option<String>)> = fall.uses.iter().filter(|u| locals.contains(&u.lender)).map(|u| (u.mutable, u.to.clone())).collect();
        uses.dedup();
        let part = |path: &str| path == name || path.strip_prefix(name).is_some_and(|rest| rest.starts_with(['.', '[']));
        let mut moved_to: Vec<String> = fall.moves.iter().filter(|(path, _)| part(path)).map(|(_, to)| to.trim_end_matches("()").to_owned()).collect();
        moved_to.dedup();
        let repoint = fall.repoints.iter().find(|(holder, _, _)| holder == name).map(|(_, rhs, lenders)| (rhs.clone(), lenders.clone()));
        if uses.is_empty() && moved_to.is_empty() && repoint.is_none() { continue; }
        let (path, guard_row) = match fall.path {
            CondPath::Guard(line) => (CondPathKind::Guard, line),
            CondPath::Else => (CondPathKind::Else, 0),
            CondPath::NoElse => (CondPathKind::NoElse, 0),
            CondPath::While => (CondPathKind::While, 0),
        };
        // (The lanes the false path goes on on: an arm that starts on the
        // row, the next arm's or the `else`'s; else a lane through it.)
        let mut lanes_at: Vec<Leg> = plan_branches.values().filter(|pb| pb.divides()).flat_map(|pb| &pb.arms)
            .filter(|a| matches!(path, CondPathKind::Guard | CondPathKind::Else) && a.rows.is_some_and(|(from, _)| from == row))
            .filter_map(|a| a.legs.first()).map(|leg| lane_of(&plan_branches, leg, row, true)).collect();
        if lanes_at.is_empty() {
            lanes_at = lanes.iter().filter(|(_, l)| l.spans.iter().any(|sp| sp.from <= row && sp.to > row)).map(|(lane, _)| lane.clone()).collect();
        }
        lanes_at.sort();
        lanes_at.dedup();
        for lane in lanes_at {
            let Some(span) = lanes.get(&lane).and_then(|l| l.spans.iter().find(|sp| sp.from <= row && sp.to > row)) else { continue };
            // (A move explains only a place that may have been moved there:
            // the paths that failed the test before it left it whole.)
            let moved_to = if span.state.init == Init::Maybe { moved_to.clone() } else { Vec::new() };
            if uses.is_empty() && moved_to.is_empty() && repoint.is_none() { continue; }
            let why = CondWhy {     };
            // (The place's mark already on the row and lane says it.)
            let here: Vec<usize> = boundaries.iter().enumerate()
                .filter(|(_, b)| b.row == row && lane_of(&plan_branches, &b.leg, b.row, true) == lane).map(|(i, _)| i).collect();
            if let Some(&i) = here.iter().find(|&&i| boundaries[i].structure == "join").or(here.first()) {
                boundaries[i].cond_why = Some(why);
                continue;
            }
            let route = arena.route(leg_arm_list(&span.leg).into_iter().map(|(branch, index)| ArmId { branch, index }).collect(), &span.leg);
            let site = arena.derived(place_ix, "guard_fail", span.sites.from, route, row);
            boundaries.push(ModelBoundary { row, leg: span.leg.clone(), structure: "guard_fail", cond_why: Some(why), sites: vec![site], ..Default::default() });
        }
    }
    // A call that never returns, on the row a lane's line ends on with
    // no mark of its own: the place's path ends there (the code after
    // the call never runs).
    for (row, call, at, panics) in &routes.diverging {
        for (lane, l) in lanes {
            // (Only a line whose route reaches the call: its last run
            // ends at a site of the call's row, not one cut short there
            // beside a sibling arm's code.)
            let Some(span) = l.spans.iter().find(|sp| sp.to == *row && sp.sites.to.is_some_and(|s| arena.get(s).preferred_row as usize == *row)) else { continue };
            if l.spans.iter().any(|n| n.from == *row) { continue; }
            // (A storage boundary with nothing to state, a cell that
            // starts or ends with no effect on the row, draws no dot.)
            // (geoR: `painted`, the one notion of a drawn mark.)
            let marked = boundaries.iter().any(|b| b.row == *row && painted(b, &plan_branches) && (b.selection.is_dot() || !b.effects.is_empty() || b.changed || b.call.is_some())
                && lane_of(&plan_branches, &b.leg, b.row, true) == *lane);
            // (A local closure's call that never returns: MIR goes on past
            // it, so a mark of the row, the place's lend to the call, says
            // nothing of the end. Its mark says why the line ends.)
            let stated = boundaries.iter().any(|b| b.row == *row && b.never_returns.is_some() && lane_of(&plan_branches, &b.leg, b.row, true) == *lane);
            if stated || marked { continue; }
            let route = arena.route(leg_arm_list(&span.leg).into_iter().map(|(branch, index)| ArmId { branch, index }).collect(), &span.leg);
            let site = arena.derived(place_ix, "never_returns", span.sites.to.or(span.sites.from), route, *row);
            boundaries.push(ModelBoundary { row: *row, leg: span.leg.clone(), structure: "never_returns", call: Some(call.clone()),
                never_returns: Some((*at, *panics)), sites: vec![site], ..Default::default() });
        }
    }
    // A loop's closing brace where a lane's line ends with no mark of
    // its own: the pass goes round again from there, or (for a loop
    // nothing breaks out of) the code after it never runs. A boundary
    // of its own says so.
    for lp in routes.loops.iter().filter(|lp| lp.goes_round) {
        for (lane, l) in lanes {
            let Some(span) = l.spans.iter().find(|sp| sp.to == lp.end && !l.spans.iter().any(|n| n.from == lp.end)) else { continue };
            // (An arm's lane that ends where its branch joins, or before
            // the loop starts, ends there: only a loop inside the arm.)
            let arm_branch = l.arm.as_ref().and_then(|a| plan_branches.get(&a.branch));
            // (geoM: a loop test's pass arm goes round at the brace.)
            let pass_arm = l.arm.as_ref().zip(arm_branch).and_then(|(a, b)| b.arms.iter().find(|x| x.index == a.index)).is_some_and(|x| x.latch_row == Some(lp.end));
            if !pass_arm && arm_branch.is_some_and(|b| b.join.is_some_and(|j| j <= lp.end) || b.fork.is_some_and(|f| f >= lp.head)) { continue; }
            let on_lane = |b: &ModelBoundary| lane_of(&plan_branches, &b.leg, b.row, true) == *lane;
            // (D31: a binding declared inside the loop's body, a `for`
            // pattern or a `let` in the block: its storage ends with
            // each pass. A temporary, or a place declared before the
            // loop, goes round with the loop.)
            let pass_scope_locals: BTreeSet<Local> = locals.iter().copied().filter(|l| routes.bindings.contains(l)
                && routes.decl_spans.get(l).is_some_and(|d| lp.span.contains(*d))).collect();
            let pass_scope = !pass_scope_locals.is_empty();
            // (A place declared before a loop no normal path leaves has
            // no scope end at the loop's closing brace: the pass goes
            // round there, and the code after the loop never runs. A
            // cleanup the brace's row is given there is its exits', which
            // their own marks state (`return`, `?`): it ends nothing of
            // the pass.)
            let exits_cleanup = |b: &ModelBoundary| !lp.ends && !pass_scope && b.row == lp.end && b.structure == "cleanup"
                && !b.effects.is_empty() && b.effects.iter().all(|e| matches!(e, EffectKind::ScopeEnd | EffectKind::StorageDead | EffectKind::Drop));
            // (A storage boundary with nothing to state draws no dot, nor
            // the fork or join of a branch that doesn't divide the place:
            // geoR's `painted`.)
            let marked = boundaries.iter().any(|b| b.row == lp.end && painted(b, &plan_branches) && (b.selection.is_dot() || !b.effects.is_empty() || b.looped.is_some()) && on_lane(b) && !exits_cleanup(b));
            // (Nor where the line ends before, at the place's scope end
            // on the lane: the rest of the run isn't drawn.)
            // (A drop on an exit's path, on an arm that leaves, ends
            // that path only.)
            let exit_path = |b: &ModelBoundary| leg_arm_list(&b.leg).iter().any(|(k, i)| plan_branches.get(k)
                .and_then(|pb| pb.arms.iter().find(|a| a.index == *i)).is_some_and(PlaceArm::leaves_branch));
            // (A drop of the old value where the place is assigned
            // again ends nothing: the new value goes round.)
            let reassigned = |b: &ModelBoundary| boundaries.iter().any(|x| x.row == b.row && x.leg == b.leg && x.effects.contains(&EffectKind::Init));
            // (A temporary's drop ends it: nothing assigns a temporary
            // again. A nested `for` loop's iterator, dropped where that
            // loop ends, holds nothing at the outer loop's brace.)
            let ended = boundaries.iter().any(|b| b.row >= span.from && b.row <= lp.end && on_lane(b) && !exit_path(b) && !exits_cleanup(b)
                && (b.effects.iter().any(|e| matches!(e, EffectKind::ScopeEnd | EffectKind::StorageDead | EffectKind::TempDrop))
                    || b.effects.contains(&EffectKind::Drop) && !reassigned(b)));
            // (The dot says the place still holds its value at the
            // brace (D13, D30), so only where the run reaching the brace
            // owns a whole value: not a temporary whose payload a pattern
            // moved out.)
            if debug().lane {
                eprintln!("RV3_LOOP_END {name} lane {lane:?} end {} span {}..{} {} marked {marked} ended {ended} ends {}", lp.end, span.from, span.to, span.state.init, lp.ends);
            }
            if marked || ended || span.state.init != Init::Own { continue; }
            let route = arena.route(leg_arm_list(&span.leg).into_iter().map(|(branch, index)| ArmId { branch, index }).collect(), &span.leg);
            let site = arena.site(place_ix, SiteOrigin::Control { branch: None, role: "loop_end", point: lp.head_at.map(SegmentPoint::Before) }, route, lp.end, None, None, Vec::new());
            if let Some(from) = span.sites.from { arena.edge(from, site, FlowRole::Derived, false); }
            boundaries.push(ModelBoundary { row: lp.end, leg: span.leg.clone(), structure: "loop_end", looped: Some(*lp), pass_scope,  sites: vec![site], ..Default::default() });
        }
    }
    if debug().seam_census {
        for (lane, l) in lanes {
            for (i, sp) in l.spans.iter().enumerate() {
                if sp.arrival != Arrival::Seam || i > 0 && l.spans[i - 1].to == sp.from { continue; }
                let tags: Vec<&str> = seam_tags.iter().filter(|(lg, r, _)| *r == sp.from && (lg == &sp.leg || lg.is_empty())).map(|(_, _, t)| *t).collect();
                let kinds: Vec<String> = samples.iter().filter(|smp| smp.row == sp.from && leg_label(&smp.leg) == sp.leg).map(|smp| format!("{:?}", smp.boundary).split('(').next().unwrap_or("").to_owned()).collect::<BTreeSet<_>>().into_iter().collect();
                eprintln!("RV3_SEAM\t{name}\t{}\t{lane}\t{}\t{}\t{:?}\t{:?}", sp.from, sp.state.init, sp.leg, tags, kinds);
            }
            for (i, sp) in l.spans.iter().enumerate() {
                if l.spans.get(i + 1).is_some_and(|n| n.from == sp.to) { continue; }
                let next = lane_points.get(&sp.leg).and_then(|ps| ps.iter().find(|o| o.row >= sp.to)).map(|o| (o.row, o.state.as_ref().map(|s| s.init)));
                let tags: Vec<&str> = seam_tags.iter().filter(|(_, r, _)| *r == sp.to).map(|(_, _, t)| *t).collect();
                let kinds: Vec<String> = samples.iter().filter(|smp| smp.row == sp.to && leg_label(&smp.leg) == sp.leg).map(|smp| format!("{:?}", smp.boundary).split('(').next().unwrap_or("").to_owned()).collect::<BTreeSet<_>>().into_iter().collect();
                let bnds: Vec<String> = boundaries.iter().filter(|b| b.row == sp.to).map(|b| format!("{}:{}:{:?}", b.leg, b.structure, b.effects)).collect();
                eprintln!("RV3_END\t{name}\t{}\t{lane}\t{}\t{}\t{:?}\t{:?}\t{:?}\t{:?}", sp.to, sp.state.init, sp.leg, next, tags, kinds, bnds);
            }
        }
    }

}

/// Stage 9 of `BodyModel::place`: runs `scope_end_runs`, geo7b loop-exit-start
/// trimming and `continue` exit-reach extension, S2 `staged_branches` tagging,
/// and `span_cells`, then assembles the final `PlaceModel`.
#[allow(clippy::too_many_arguments)]
fn trim_loop_exit_lanes_and_finalize(
    p: &PlaceCtx<'_>,
    st: PlaceState,
    bf: BranchForkInfo,
    li: LegIntervals,
    bpo: BranchPlanOutput,
    mut lanes: BTreeMap<Leg, PlaceLane>,
    never_rows: &BTreeSet<usize>,
    arena: &mut SiteArena,
) -> PlaceModel {
    let i = p.input;
    let (name, locals, routes) = (i.name, i.locals, i.routes);
    let place_ix = p.place_ix;
    let completion = p.completion();
    let BranchForkInfo { tracked, joins, arm_joins, .. } = bf;
    let LegIntervals { legs, holes, unobserved_rows, live, live_within, lane_points } = li;
    let BranchPlanOutput { cells, plan_branches, cover, arm_real } = bpo;
    let PlaceState {
        mut boundaries, selections, attachments, unexplained, borrow_receipts,
        cell_after, checked_loan_cells, join_cells, cell_before, carried,
        row_occurrences, ..
    } = st;
    // geo7c: scope-end runs before geo7b's loop-exit-start pass, so a
    // scope-end run never re-introduces a mid-air stroke starting on an
    // unmarked row inside a loop (`loop_back_edge_move_992` `u@L86-87`).
    scope_end_runs(arena, &mut lanes, &boundaries, &cells, &plan_branches, &lane_points);
    // geo7b (item 2): the line past a loop starts on the first row past
    // it, where the loop's exits land, never inside the loop. A stroke
    // that starts on a row of the loop after its head (up to its closing
    // brace) with no mark of the place there, and passes rows inside the
    // loop where no path drawn on its lane holds a value in use (no
    // running cell below its first row: the rows a `break`, or the
    // head's exit, skips), starts on the first row past the loop instead
    // (or at the first mark of the place on the lane in the loop below
    // its row); one that ends inside the loop is no stroke at all. (Not
    // an arm's lane leaving its fork, nor a lane whose arms rejoin it on
    // the row, nor a pass's run to its latch.)
    if tracked {
        // (Not the join of a branch no arm of which reaches it: no dot
        // is drawn there.)
        let unreached = |b: &ModelBoundary| b.structure == "join" && b.branch.as_ref().and_then(|k| plan_branches.get(k))
            .is_some_and(|pb| pb.arms.iter().all(PlaceArm::leaves_branch));
        let marked = |lane: &Leg, row: usize| boundaries.iter().any(|b| b.row == row && painted(b, &plan_branches) && !unreached(b)
            && (b.selection.is_dot() || !b.effects.is_empty() || b.changed || b.looped.is_some() || b.looped_exit.is_some())
            && mark_lane(&plan_branches, b) == *lane);
        let dead_rows_in = |a: usize, b: usize| never_rows.range(a..=b).next().is_some();
        for (lane, l) in lanes.iter_mut() {
            let arm_fork = l.arm.as_ref().and_then(|a| plan_branches.get(&a.branch)).and_then(|pb| pb.fork);
            let mut out: Vec<LaneSpan> = Vec::new();
            // (A stroke that goes on from another on the lane, a jump's
            // landing included, starts nothing.)
            let ends: BTreeSet<(usize, usize)> = l.spans.iter().map(|o| (o.from, o.to)).collect();
            for sp in std::mem::take(&mut l.spans) {
                // (Not a pass's run to its latch, `latch`: it goes round.)
                let starts = !sp.jump && sp.state.has_value() && arm_fork != Some(sp.from) && !sp.sites.rules.contains(&"latch")
                    && !ends.iter().any(|&(f, t)| f < sp.from && sp.from <= t);
                let rejoined = plan_branches.values().any(|pb| pb.divides() && pb.lane.as_ref() == Some(lane) && pb.join == Some(sp.from)
                    && pb.arms.iter().any(|a| !a.leaves_branch()));
                let lp = routes.loops.iter().filter(|lp| lp.ends && lp.head < sp.from && sp.from <= lp.end).min_by_key(|lp| lp.end - lp.head).copied();
                // (A row only the borrow checker's imaginary edges reach
                // is code that never runs, which its note's stroke says:
                // not a skipped row.)
                let skipped = |lp: &LoopSpan| !cells.cells.iter().any(|((p, r), c)| (!c.runs || c.live()) && *r > sp.from && *r < lp.end
                    && cells::drawn_lane_of(&plan_branches, &p.arms(), *r) == *lane)
                    && !dead_rows_in(sp.from, lp.end);
                if debug().lane && starts && lp.is_some() {
                    eprintln!("RV3_LOOP_EXIT_TRY {name} lane {lane} {}..{} rejoined {rejoined} marked {} skipped {}", sp.from, sp.to, marked(lane, sp.from), lp.is_some_and(|lp| skipped(&lp)));
                }
                // (On an arm's lane, only a stroke that goes on past the
                // loop: one inside it may follow the arm's inactive stretch.)
                let past = |lp: &LoopSpan| l.arm.is_none() || sp.to > lp.end;
                // (It starts at the first mark of the place on the lane
                // below its row, if one is in the loop: a value the
                // loop's `break` gives, received on the closing row.)
                let first_mark = |lp: &LoopSpan| (sp.from + 1..=lp.end).find(|&r| marked(lane, r)).unwrap_or(lp.end + 1);
                match lp.filter(|lp| starts && !rejoined && past(lp) && !marked(lane, sp.from) && skipped(lp)) {
                    Some(lp) if sp.to > first_mark(&lp) => {
                        let from = first_mark(&lp);
                        if debug().lane { eprintln!("RV3_LOOP_EXIT_START {name} lane {lane} {}..{} -> {from}", sp.from, sp.to); }
                        let row_sites = sp.row_sites.iter().filter(|(r, _)| *r >= from).copied().collect();
                        out.push(LaneSpan { from, row_sites, ..sp });
                    }
                    // (geo8, item 3: a stroke past the loop in the state the
                    // borrow checker merges there, `maybe`, from the loop's
                    // last row, `for _ in 0..k { u = …; drop(u); }` where u
                    // may still hold the value the loop never replaced: it
                    // goes on from the lane's last mark in the loop, where
                    // its last stroke there ends.)
                    Some(lp) if sp.state.init == Init::Maybe && sp.from == lp.end && sp.to > lp.end
                        && out.iter().filter(|o| !o.jump && o.from < o.to && lp.head < o.to && o.to < sp.from).map(|o| o.to).max()
                            .is_some_and(|f| marked(lane, f)) => {
                        let from = out.iter().filter(|o| !o.jump && o.from < o.to && lp.head < o.to && o.to < sp.from).map(|o| o.to).max().unwrap_or(sp.from);
                        if debug().lane { eprintln!("RV3_LOOP_EXIT_START {name} lane {lane} {}..{} -> {from} (maybe, from the loop's last mark)", sp.from, sp.to); }
                        out.push(LaneSpan { from, ..sp });
                    }
                    Some(lp) => { if debug().lane { eprintln!("RV3_LOOP_EXIT_START {name} lane {lane} {}..{} dropped (loop end {})", sp.from, sp.to, lp.end); } }
                    None => out.push(sp),
                }
            }
            l.spans = out;
        }
        // geo7b (item 3): an arm whose path goes round its loop by a
        // `continue` (every exit written in it is one) and whose lane's stroke
        // stops on a row above its exit's, where its exit's mark is
        // drawn on the lane: the stroke runs on to that mark, where the
        // cell table has the path that lane draws still holding the
        // value in use leaving the row the stroke stops on (its end is
        // the exit's, on the way out: a `continue`'s scope end).
        for (lane, l) in lanes.iter_mut() {
            let Some(arm) = l.arm.as_ref().and_then(|a| plan_branches.get(&a.branch)?.arms.iter().find(|x| x.index == a.index)) else { continue };
            let Some(exit) = arm.exit_row().filter(|_| arm.leaves_branch() && arm.latch_row.is_none() && arm.goes_round) else { continue };
            let Some(last) = l.spans.iter_mut().filter(|sp| !sp.jump).max_by_key(|sp| sp.to) else { continue };
            let row = last.to;
            // (Nor across a loop nested in the arm: its rows are its own
            // lanes'.)
            if row >= exit || !live_value(&last.state) || !marked(lane, exit) || routes.loops.iter().any(|lp| row < lp.head && lp.head <= exit) { continue; }
            let on_lane = |p: &cells::PathKey, r: usize| cells::drawn_lane_of(&plan_branches, &p.arms(), r) == *lane;
            let held = cells.cells.iter().any(|((p, r), c)| *r == row && c.runs && on_lane(p, *r) && c.after.as_ref().is_some_and(live_value));
            let ended = cells.cells.iter().any(|((p, r), c)| *r == row && c.runs && on_lane(p, *r) && !c.after.as_ref().is_some_and(Permission::has_value));
            if !held || ended { continue; }
            if debug().lane { eprintln!("RV3_EXIT_REACH {name} lane {lane} {}..{} -> {exit}", last.from, row); }
            last.to = exit;
        }
    }
    if let Some(done) = completion.filter(|_| boundaries.iter().any(|b| b.staged.is_some())) {
        let staging = StagedBinding { row: done.row, at: done.reads.first().copied(), init: done.init, pattern: done.pattern };
        for b in boundaries.iter_mut().filter(|b| b.structure == "join" && b.row < done.row) {
            let at = b.point.and_then(|p| point_locations(p).first().copied());
            if b.branch.as_ref().is_some_and(|key| done.inner.contains(key)) || at.is_some_and(|at| p.staged(at, b.row).is_some()) {
                b.staged = Some(staging);
            }
        }
    }
    // cn2 F6: each span row's cell, from its run's first site.
    let mut lanes = lanes;
    // A final match in a loop can fold two different paths onto
    // one span. Only a break reaches the next statement. The arms
    // that repeat instead run up to the brace, without joining the
    // break there. Keep both anchors of this span and its existing
    // row cuts. Its two pieces have no ownership event between them.
    for ((leg, head), round) in st.repeating {
        let Some(lp) = routes.loops.iter().find(|lp| lp.head_at == Some(head)) else { continue };
        let Some(lane) = lanes.get_mut(&leg) else { continue };
        let Some(pass) = lane.spans.iter_mut().find(|sp| {
            !sp.jump && sp.leg == leg && sp.from < lp.end && lp.end < sp.to
                && sp.sites.rules == ["latch", "observed"] && sp.state != round
                && plan_branches.values().any(|b| b.parent == leg && b.divides()
                    && b.join == Some(sp.from)
                    && b.arms.iter().any(|a| a.breaks_to == Some(lp.end))
                    && b.arms.iter().any(|a| a.latch_row == Some(lp.end)))
        }) else { continue };
        pass.before_latch = Some(Box::new((lp.end, round)));
    }
    span_cells(arena, &mut lanes);
    if debug().lane {
        for (lane, pl) in &lanes { for sp in &pl.spans {
            eprintln!("RV3_SPAN {name} lane [{lane}] {}..{} {} leg [{}] jump {} rules {:?}", sp.from, sp.to, sp.state.init, sp.leg, sp.jump, sp.sites.rules);
        } }
    }
    let plan = PlacePlan { branches: plan_branches, cover, lanes };
    PlaceModel { name: name.to_owned(), place_ix,  local: (locals.len() == 1).then(|| locals.iter().next().map(|l| l.index())).flatten(), locals: locals.clone(), cell_after, checked_loan_cells,  cell_before, legs,    borrow_receipts, boundaries,     live, carried,  plan,
        contents: BTreeMap::new(), runtime_targets: BTreeMap::new(), carried_contents: BTreeMap::new(), iterator_contents: BTreeMap::new(), occurrences: row_occurrences,  
        alternative_stores: BTreeSet::new(),  left_arms: BTreeSet::new() }

}

/// An arm that is nothing but its exit (`let Some(x) = o else { continue; };`)
/// has no code of its own to observe a place at. Its path still arrives at the
/// exit with what the place holds there, and leaves by it: observed where the
/// exit's edge departs.
fn observe_bare_exits(p: &PlaceCtx<'_>, lane_points: &mut BTreeMap<Leg, Vec<Observation>>,
    plan_branches: &BTreeMap<BranchId, PlaceBranch>, arena: &mut SiteArena) {
    let i = p.input;
    for (key, branch) in plan_branches.iter().filter(|(_, b)| b.divides()) {
        for arm in branch.arms.iter().filter(|a| !a.observed && a.leaves_branch()) {
            let [row] = arm.exits[..] else { continue };
            let leg = branch.parent.child(*key, arm.index);
            if branch.fork.is_none_or(|f| row <= f) || lane_points.keys().any(|l| l.starts_with(&leg)) { continue; }
            let departs = i.routes.exit_points.iter().filter(|e| matches!(e.kind, ExitKind::Break | ExitKind::Continue)
                && e.route.last().is_some_and(|a| branch_key(a.branch) == *key && a.index == arm.index)).flat_map(|e| &e.departure).next();
            let Some(&(from, at)) = departs else { continue };
            // (Several exits can share the scope ends that follow: the state
            // on this arm's own way into them.)
            let ways = [SegmentPoint::Edge { from, to: at }, SegmentPoint::Before(from), SegmentPoint::Before(at)];
            let Some((point, state)) = ways.into_iter().find_map(|w| i.table.row_plan_cell(i.function, i.column, w).map(|c| (w, Drawn::of(c.cell).permission()))) else { continue };
            let cref = Some(CellRef::Point(point));
            let route = arena.route(leg_arm_list(&leg).into_iter().map(|(branch, index)| ArmId { branch, index }).collect(), &leg);
            let site = arena.site(p.place_ix, SiteOrigin::Point { point, why: "bare_exit" }, route, row, cref, cref, Vec::new());
            lane_points.insert(leg, vec![Observation { row, state: Some(state), at: Some(at), site }]);
        }
    }
}

/// The last arm of a `match` is reached from every test that failed, so MIR
/// binds its pattern (and moves a part out) on no arm's path yet. What the
/// binding leaves is the arm's from there on.
fn bind_on_the_arm(p: &PlaceCtx<'_>, lane_points: &mut BTreeMap<Leg, Vec<Observation>>, plan_branches: &BTreeMap<BranchId, PlaceBranch>) {
    let mut bound: Vec<(Leg, Observation)> = Vec::new();
    for (leg, points) in lane_points.iter() {
        for pair in points.windows(2) {
            let (before, after) = (&pair[0], &pair[1]);
            let Some((key, index)) = after.at.and_then(|at| p.input.routes.committed_arms.get(&at)) else { continue };
            if before.at != after.at || before.state == after.state || leg_arm_list(leg).iter().any(|(k, _)| k == key)
                || !after.state.as_ref().is_some_and(Permission::has_value) { continue; }
            let Some(branch) = plan_branches.get(key).filter(|b| b.divides()) else { continue };
            let on_arm = branch.arms.iter().find(|a| a.index == *index).and_then(|a| a.rows).is_some_and(|(lo, hi)| lo <= after.row && after.row <= hi);
            let arm = leg.child(*key, *index);
            if on_arm && lane_points.get(&arm).is_some_and(|ps| ps.iter().any(|o| o.row > after.row)) { bound.push((arm, after.clone())); }
        }
    }
    for (arm, point) in bound {
        let points = lane_points.get_mut(&arm).expect("an observed arm");
        let at = points.iter().position(|o| o.row > point.row).unwrap_or(points.len());
        points.insert(at, point);
    }
}

/// What the page reads of a place: its marks, its cells and which leg is
/// live on each row. The lines come from the compiler's graph
/// (`graph_lines`); how the old plan would draw them is for the claims.
fn without_plan(p: &PlaceCtx<'_>, arena: &mut SiteArena) -> PlaceModel {
    let mut st = PlaceState::default();
    collect_sample_observations(p, &mut st, arena);
    apply_extras_and_terminals(p, &mut st, arena);
    collect_branch_joins_and_forks(p, &mut st, arena);
    apply_targets_completions_loops_and_dead(p, &mut st, arena);
    let li = build_leg_intervals_and_terminals(p, &mut st, arena);
    let locals = p.input.locals;
    PlaceModel { name: p.input.name.to_owned(), place_ix: p.place_ix, local: (locals.len() == 1).then(|| locals.iter().next().map(|l| l.index())).flatten(), locals: locals.clone(),
        cell_after: st.cell_after, checked_loan_cells: BTreeMap::new(), cell_before: BTreeMap::new(), legs: BTreeMap::new(), borrow_receipts: Vec::new(),
        boundaries: st.boundaries, live: li.live, carried: BTreeMap::new(), plan: PlacePlan::default(),
        contents: BTreeMap::new(), runtime_targets: BTreeMap::new(), carried_contents: BTreeMap::new(), iterator_contents: BTreeMap::new(), occurrences: BTreeMap::new(),
        alternative_stores: BTreeSet::new(), left_arms: BTreeSet::new() }
}

/// Entry point for building a single `PlaceModel` through its nine named stages.
pub(super) fn build_place(input: PlaceInput<'_>, arena: &mut SiteArena) -> PlaceModel {
    let mut p = PlaceCtx::new(&input, arena);
    if !arena.proof { return without_plan(&p, arena); }
    // (geo9: the exits whose stub has no arm to fork from, read off the
    // cells without their own arms.)
    let mut cells = place_cells(&p);
    p.find_exit_arms(&cells);
    // The only change to a routed cell here is the extra arm on
    // a departing path. Without one this is already the final table.
    if !p.exit_arms.is_empty() { cells = place_cells(&p); }
    let mut st = PlaceState::default();
    collect_sample_observations(&p, &mut st, arena);
    let passing = apply_extras_and_terminals(&p, &mut st, arena);
    let bf = collect_branch_joins_and_forks(&p, &mut st, arena);
    apply_targets_completions_loops_and_dead(&p, &mut st, arena);
    let mut li = build_leg_intervals_and_terminals(&p, &mut st, arena);
    let mut bpo = build_cells_and_plan_branches(&p, &mut st, &passing, &bf, &mut li, cells, arena);
    if crate::text_oracle::v2::enabled() {
        observe_bare_exits(&p, &mut li.lane_points, &bpo.plan_branches, arena);
        bind_on_the_arm(&p, &mut li.lane_points, &bpo.plan_branches);
    }
    let (lanes, never_rows) = plan_and_adjust_lanes(&p, &mut st, &mut li.lane_points, &mut bpo.plan_branches);
    synthesize_lane_boundaries(&p, &mut st, bf.tracked, &li.lane_points, &bpo.plan_branches, &lanes, arena);
    trim_loop_exit_lanes_and_finalize(&p, st, bf, li, bpo, lanes, &never_rows, arena)
}
