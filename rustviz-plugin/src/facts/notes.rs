//! The notes a figure owes where it draws less than what runs (N2): code
//! that never runs, `let … else` bindings that exist only if the pattern
//! matches, and loops drawn as one pass. From MIR: the borrow checker's
//! CFG against the one that runs (`BodyFacts::dead_lines`), each binding's
//! store and each loop's edges. Never from names or line shapes.

use crate::row_space::RowOf;
use std::collections::{BTreeMap, BTreeSet};

use rustc_middle::mir::{BasicBlock, Body, Location, Operand, Rvalue, StatementKind, TerminatorKind};
use rustc_middle::ty::TyCtxt;

/// Why a region of checked code never runs: how every edge into it from
/// the borrow checker's CFG is one that never runs.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum DeadCause {
    /// Only an imaginary edge reaches it (`FalseEdge`): the pattern tested
    /// on this row always matches, so the code after its failure never runs.
    Pattern { row: usize },
    /// Only the other target of a switch on a constant reaches it: the
    /// condition on this row is always `value`.
    Constant { row: usize, value: bool },
    /// Built MIR has no incoming path, and borrowck MIR has no region here.
    Unreachable,
    /// The edges into it differ, or aren't one of the above.
    Unknown,
}

/// A region of code the borrow checker checks but that never runs: rows
/// `rows.0..=rows.1` of one connected set of such MIR blocks, with no row
/// between them that runs.
#[derive(Clone, Debug)]
pub(crate) struct DeadRegion {
    pub rows: (usize, usize),
    pub cause: DeadCause,
    /// The rows within `rows` (as `(first, last)` runs) that hold code no
    /// path reaches, even in the borrow checker's CFG: code after a
    /// diverging expression (`return`, `break`, `panic!`, a `-> !` call).
    /// rustc builds it into MIR unreachable and removes it before the
    /// borrow checker runs, so it isn't checked (`unreachable_built_spans`).
    pub unreachable: Vec<(usize, usize)>,
}

thread_local! {
    /// Per body (by its `LocalDefId`'s index), the spans of the code in
    /// its MIR as built that no edge from its entry reaches (`record_built`).
    static UNREACHABLE_BUILT: std::cell::RefCell<BTreeMap<u32, Vec<rustc_span::Span>>> = const { std::cell::RefCell::new(BTreeMap::new()) };
}

/// Records, from a body's MIR as built (`build_mir_inner_impl`, before
/// `mir_built`'s `SimplifyCfg` removes the blocks no edge reaches, so
/// before the borrow checker), the spans of the code in those blocks: what
/// the student wrote after a diverging expression. Only code that does
/// something (an assignment, a call, a test), not a scope's storage
/// markers, drops, jumps or a block's `()` value.
pub(crate) fn record_built<'tcx>(tcx: TyCtxt<'tcx>, def: rustc_span::def_id::LocalDefId, body: &Body<'tcx>) {
    let mut reached = BTreeSet::new();
    let mut work = vec![rustc_middle::mir::START_BLOCK];
    while let Some(b) = work.pop() {
        if reached.insert(b) { work.extend(body.basic_blocks[b].terminator().successors()); }
    }
    let mut spans = Vec::new();
    // (A block that ends `unreachable` is the builder's own: the
    // `otherwise` of a match that is exhaustive, not code after a jump.)
    for (_, data) in body.basic_blocks.iter_enumerated().filter(|(b, _)| !reached.contains(b))
        .filter(|(_, data)| !matches!(data.terminator.as_ref().map(|t| &t.kind), Some(TerminatorKind::Unreachable))) {
        for st in &data.statements {
            // (A block's or loop's `()` value spans the whole block: no code
            // of its first row.)
            if matches!(&st.kind, StatementKind::Assign(a) if !a.0.ty(body, tcx).ty.is_unit())
                || matches!(st.kind, StatementKind::FakeRead(..) | StatementKind::PlaceMention(..)) {
                spans.push(st.source_info.span);
            }
        }
        let does_something = |term: &&rustc_middle::mir::Terminator<'_>| matches!(term.kind, TerminatorKind::Call { .. } | TerminatorKind::TailCall { .. }
            | TerminatorKind::Assert { .. } | TerminatorKind::SwitchInt { .. } | TerminatorKind::InlineAsm { .. } | TerminatorKind::Yield { .. });
        spans.extend(data.terminator.as_ref().filter(does_something).map(|term| term.source_info.span));
    }
    UNREACHABLE_BUILT.with(|m| { m.borrow_mut().insert(def.local_def_index.as_u32(), spans); });
}

/// The spans `record_built` recorded for `def` (none if its MIR was never
/// built in this session).
pub(crate) fn unreachable_built_spans(def: rustc_span::def_id::LocalDefId) -> Vec<rustc_span::Span> {
    UNREACHABLE_BUILT.with(|m| m.borrow().get(&def.local_def_index.as_u32()).cloned().unwrap_or_default())
}

/// Each region's `unreachable` runs: the lines of `unreachable` within its
/// rows, a run broken where a row with checked code lies between two.
pub(crate) fn with_unreachable(regions: &mut [DeadRegion], unreachable: &BTreeSet<usize>, checked_rows: &BTreeSet<usize>) {
    for region in regions {
        let mut runs: Vec<(usize, usize)> = Vec::new();
        for &r in unreachable.range(region.rows.0..=region.rows.1) {
            match runs.last_mut() {
                Some((_, hi)) if checked_rows.range(*hi + 1..r).next().is_none() => *hi = r,
                _ => runs.push((r, r)),
            }
        }
        region.unreachable = runs;
    }
}

/// The store a `let … else` makes to one of its bindings (`x = (o as
/// Some).0`): it runs only on the path where the pattern matched.
#[derive(Clone, Debug)]
pub(crate) struct LetElseStore {
    pub at: Location,
    pub local: rustc_middle::mir::Local,
    /// The row the store is drawn on (past the `else` block).
    pub row: usize,
}

/// The dead regions of a body (`dead_lines`), each a connected set of
/// checked blocks that never run, split where a row that runs lies between
/// its rows.
pub(crate) fn dead_regions<'tcx>(
    tcx: TyCtxt<'tcx>, body: &Body<'tcx>, checked: &BTreeSet<BasicBlock>, dead: &BTreeSet<BasicBlock>,
    rows: &BTreeMap<Location, usize>, dead_lines: &BTreeSet<usize>, run_lines: &BTreeSet<usize>,
    line_of: &dyn Fn(rustc_span::Span) -> usize,
) -> Vec<DeadRegion> {
    let preds = body.basic_blocks.predecessors();
    let mut seen = BTreeSet::new();
    let mut out = Vec::new();
    for &start in dead {
        if !seen.insert(start) { continue; }
        let (mut component, mut work) = (BTreeSet::from([start]), vec![start]);
        while let Some(b) = work.pop() {
            let next = body.basic_blocks[b].terminator().successors().chain(preds[b].iter().copied());
            for n in next.collect::<Vec<_>>() {
                if dead.contains(&n) && seen.insert(n) { component.insert(n); work.push(n); }
            }
        }
        let mut causes = BTreeSet::new();
        for &b in &component {
            for &p in preds[b].iter().filter(|p| checked.contains(p) && !component.contains(p)) {
                causes.insert(edge_cause(tcx, body, p, b, line_of));
            }
        }
        let cause = match causes.len() { 1 => *causes.first().expect("one cause"), _ => DeadCause::Unknown };
        let lines: BTreeSet<usize> = rows.iter().filter(|(l, r)| component.contains(&l.block) && dead_lines.contains(r)).map(|(_, r)| *r).collect();
        let mut run: Option<(usize, usize)> = None;
        for &r in &lines {
            match run {
                Some((lo, hi)) if !run_lines.iter().any(|&x| x > hi && x < r) => run = Some((lo, r)),
                Some(done) => { out.push(DeadRegion { rows: done, cause, unreachable: Vec::new() }); run = Some((r, r)); }
                None => run = Some((r, r)),
            }
        }
        if let Some(done) = run { out.push(DeadRegion { rows: done, cause, unreachable: Vec::new() }); }
    }
    out.sort_by_key(|r| r.rows);
    out
}

/// Why the edge from the block `from`, which runs, into `to` never runs.
fn edge_cause<'tcx>(tcx: TyCtxt<'tcx>, body: &Body<'tcx>, from: BasicBlock, to: BasicBlock, line_of: &dyn Fn(rustc_span::Span) -> usize) -> DeadCause {
    let term = body.basic_blocks[from].terminator();
    let row = line_of(term.source_info.span);
    match &term.kind {
        TerminatorKind::FalseEdge { imaginary_target, real_target } if *imaginary_target == to && *real_target != to => DeadCause::Pattern { row },
        TerminatorKind::SwitchInt { discr, targets } => match constant_bool(tcx, body, from, discr) {
            Some(value) if targets.target_for_value(u128::from(value)) != to => DeadCause::Constant { row, value },
            _ => DeadCause::Unknown,
        },
        _ => DeadCause::Unknown,
    }
}

/// Why no edge into a join only the borrow checker reaches runs: each
/// edge's source walked back through the blocks that never run (one
/// predecessor each) to the edge out of a block that does.
pub(crate) fn join_cause<'tcx>(
    tcx: TyCtxt<'tcx>, body: &Body<'tcx>, executes: &dyn Fn(BasicBlock) -> bool, join: BasicBlock, incoming: &[Location],
    line_of: &dyn Fn(rustc_span::Span) -> usize,
) -> DeadCause {
    let preds = body.basic_blocks.predecessors();
    let mut causes = BTreeSet::new();
    for from in incoming {
        let (mut p, mut to, mut seen) = (from.block, join, BTreeSet::new());
        let cause = loop {
            if executes(p) { break edge_cause(tcx, body, p, to, line_of); }
            match preds[p].as_slice() {
                [only] if seen.insert(p) => { to = p; p = *only; }
                _ => break DeadCause::Unknown,
            }
        };
        causes.insert(cause);
    }
    match causes.len() { 1 => *causes.first().expect("one cause"), _ => DeadCause::Unknown }
}

/// The value a switch's operand always has, where its block sets it to a
/// `bool` constant (the runtime CFG's pruning, `if true`).
fn constant_bool<'tcx>(tcx: TyCtxt<'tcx>, body: &Body<'tcx>, block: BasicBlock, discr: &Operand<'tcx>) -> Option<bool> {
    let data = &body.basic_blocks[block];
    let constant = match discr {
        Operand::Constant(c) => Some(c),
        Operand::Copy(place) | Operand::Move(place) => data.statements.last().and_then(|s| {
            let StatementKind::Assign(a) = &s.kind else { return None };
            let Rvalue::Use(Operand::Constant(c)) = &a.1 else { return None };
            (place == &a.0 && place.as_local().is_some()).then_some(c)
        }),
        _ => None,
    }?;
    constant.const_.ty().is_bool().then(|| constant.const_.try_eval_bool(tcx, body.typing_env(tcx))).flatten()
}

/// A loop as written (`loop`, `while`, `for`), for its one-pass note: the
/// rows it spans, the rows a pass draws, the MIR locals of the variables it
/// declares (and of a `for` pattern's, bound on its head row each pass),
/// the loops inside it, and from its MIR edges whether it ever goes round.
#[derive(Clone, Debug)]
pub(crate) struct LoopNote {
    pub head: usize,
    pub end: usize,
    pub pass: (usize, usize),
    pub declared: BTreeSet<rustc_middle::mir::Local>,
    pub pattern: BTreeSet<rustc_middle::mir::Local>,
    /// It declares variables (its pattern, a `let` in its body, a `while
    /// let` binding), which every pass that gets there makes anew.
    pub declares: bool,
    pub nested: Vec<(usize, usize)>,
    /// No back edge runs: every pass leaves the loop.
    pub at_most_once: bool,
    /// Every run enters the body: a `loop`, a `while let` whose pattern
    /// always matches, or a loop whose first pass the runtime CFG makes
    /// certain (`while true`, `for _ in 0..2`; `LoopState::always_enters`).
    pub always_enters: bool,
    pub constant_pruned_backedge: bool,
    /// The iterator has a runtime exhaustion edge.
    pub iterator_exhaustion: bool,
}

/// The body's loops (`BodyFacts::loops`, by HIR loop), not those a macro
/// wrote, nor a closure's.
pub(crate) fn loop_notes<'tcx>(
    tcx: TyCtxt<'tcx>, body: &Body<'tcx>, facts: &super::BodyFacts, def_id: rustc_span::def_id::LocalDefId,
) -> Vec<LoopNote> {
    use rustc_hir::{ExprKind, LoopSource, MatchSource, PatKind};
    struct Loops<'tcx>(Vec<&'tcx rustc_hir::Expr<'tcx>>);
    impl<'tcx> rustc_hir::intravisit::Visitor<'tcx> for Loops<'tcx> {
        fn visit_expr(&mut self, e: &'tcx rustc_hir::Expr<'tcx>) {
            if let ExprKind::Loop(..) = e.kind { self.0.push(e); }
            rustc_hir::intravisit::walk_expr(self, e);
        }
    }
    struct Bindings<'tcx>(Vec<&'tcx rustc_hir::Pat<'tcx>>);
    impl<'tcx> rustc_hir::intravisit::Visitor<'tcx> for Bindings<'tcx> {
        fn visit_pat(&mut self, p: &'tcx rustc_hir::Pat<'tcx>) {
            if matches!(p.kind, PatKind::Binding(..)) && !p.span.from_expansion() { self.0.push(p); }
            rustc_hir::intravisit::walk_pat(self, p);
        }
    }
    let mut loops = Loops(Vec::new());
    rustc_hir::intravisit::Visitor::visit_body(&mut loops, tcx.hir_body_owned_by(def_id));
    let end_line = |span: rustc_span::Span| tcx.end_row_of(span.source_callsite()).0;
    let found: Vec<(&rustc_hir::Expr<'_>, &super::LoopState)> = loops.0.into_iter()
        .filter(|l| !l.span.from_expansion() || l.span.desugaring_kind().is_some())
        .filter_map(|l| Some((l, facts.loops.get(&l.hir_id)?))).collect();
    let local = |p: &rustc_hir::Pat<'_>| facts.bindings.declarations.get(&p.hir_id).copied();
    found.iter().filter_map(|&(l, state)| {
        let ExprKind::Loop(block, _, source, _) = l.kind else { return None };
        let (head, end) = (state.row, end_line(l.span));
        let at_most_once = !state.edges.iter().any(|e| e.runs && e.kind == super::LoopEdgeKind::Backedge);
        // (An irrefutable `while let` has no pattern-failure path on which
        // to skip the body.)
        let always_matches = block.expr.is_some_and(|e| matches!(e.kind, ExprKind::If(cond, ..)
            if matches!(cond.kind, ExprKind::Let(binding) if crate::expr_visitor_utils::pat_is_irrefutable(binding.pat, tcx.typeck(binding.pat.hir_id.owner))
                || super::loop_enters_pattern(tcx, body, facts, l.span, binding.pat.span))));
        // A pass's rows: the body's, not its first line where a `for`
        // loop's iterator is made or a `loop`'s value is bound, nor its
        // last, where what leaves the loop is drawn. A `while` loop's
        // condition is checked on every pass.
        // (A loop on one or two lines has no such inner rows: its pass is
        // on all of them.)
        let from = if source == LoopSource::While { head } else { head + 1 };
        let pass = if from < end { (from, end - 1) } else { (head, end) };
        let mut bindings = Bindings(Vec::new());
        rustc_hir::intravisit::Visitor::visit_block(&mut bindings, block);
        let mut pattern = Bindings(Vec::new());
        if source == LoopSource::ForLoop {
            let next = block.expr.into_iter().chain(block.stmts.iter().filter_map(|s| match s.kind {
                rustc_hir::StmtKind::Expr(e) | rustc_hir::StmtKind::Semi(e) => Some(e),
                _ => None,
            }));
            for e in next {
                if let ExprKind::Match(_, arms, MatchSource::ForLoopDesugar) = e.kind {
                    for arm in arms { rustc_hir::intravisit::Visitor::visit_pat(&mut pattern, arm.pat); }
                }
            }
        }
        Some(LoopNote {
            head, end, pass,
            declared: bindings.0.iter().filter_map(|p| local(p)).collect(),
            pattern: pattern.0.iter().filter_map(|p| local(p)).collect(),
            declares: !bindings.0.is_empty(),
            nested: found.iter().filter(|(o, _)| o.hir_id != l.hir_id && l.span.contains(o.span))
                .map(|(o, s)| (s.row, end_line(o.span))).collect(),
            at_most_once,
            always_enters: source == LoopSource::Loop || always_matches || state.always_enters,
            constant_pruned_backedge: state.constant_pruned_backedge,
            iterator_exhaustion: source == LoopSource::ForLoop
                && state.edges.iter().any(|e| e.runs && e.kind == super::LoopEdgeKind::Exhaustion),
        })
    }).collect()
}

/// The static a transfer at `at` reads its value from (`let g = GREETING;`
/// copies through the static's address), by rustc's static identity.
pub(crate) fn static_source<'tcx>(tcx: TyCtxt<'tcx>, body: &Body<'tcx>, at: Location) -> Option<rustc_hir::def_id::DefId> {
    let StatementKind::Assign(assign) = &body.basic_blocks[at.block].statements.get(at.statement_index)?.kind else { return None };
    let (Rvalue::Use(Operand::Copy(place) | Operand::Move(place)) | Rvalue::CopyForDeref(place)) = &assign.1 else { return None };
    if place.projection.first() != Some(&rustc_middle::mir::ProjectionElem::Deref) { return None; }
    body.basic_blocks.iter().flat_map(|data| &data.statements).find_map(|stmt| match &stmt.kind {
        StatementKind::Assign(a) if a.0.as_local() == Some(place.local) => match &a.1 {
            Rvalue::Use(Operand::Constant(c)) => c.check_static_ptr(tcx),
            _ => None,
        },
        _ => None,
    })
}
