//! The notes a figure owes where it draws less than what runs (N2): code
//! that never runs, `let … else` bindings that exist only if the pattern
//! matches, and loops drawn as one pass. From MIR: the borrow checker's
//! CFG against the one that runs (`BodyFacts::dead_lines`), each binding's
//! store and each loop's edges. Never from names or line shapes.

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
        if reached.insert(b) { work.extend(crate::facts::graph::borrow_edges(body.basic_blocks[b].terminator())); }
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
    crate::portable::record_unreachable_built(def, spans);
}

/// The spans `record_built` recorded for `def` (none if its MIR was never
/// built in this session).
pub(crate) fn unreachable_built_spans(def: rustc_span::def_id::LocalDefId) -> Vec<rustc_span::Span> {
    crate::portable::unreachable_built_spans(def)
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

/// The dead regions of a body (`dead_lines`), each a connected set of
/// checked blocks that never run, split where a row that runs lies between
/// its rows.
pub(crate) fn dead_regions<'tcx>(
    tcx: TyCtxt<'tcx>, body: &Body<'tcx>, checked: &BTreeSet<BasicBlock>, dead: &BTreeSet<BasicBlock>,
    rows: &BTreeMap<Location, usize>, dead_lines: &BTreeSet<usize>, run_lines: &BTreeSet<usize>,
    line_of: &dyn Fn(rustc_span::Span) -> usize,
) -> Vec<DeadRegion> {
    let preds = crate::facts::graph::Inputs(body);
    let mut seen = BTreeSet::new();
    let mut out = Vec::new();
    for &start in dead {
        if !seen.insert(start) { continue; }
        let (mut component, mut work) = (BTreeSet::from([start]), vec![start]);
        while let Some(b) = work.pop() {
            let next = crate::facts::graph::borrow_edges(body.basic_blocks[b].terminator()).chain(preds[b].iter().copied());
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
fn edge_cause<'tcx>(_tcx: TyCtxt<'tcx>, body: &Body<'tcx>, from: BasicBlock, to: BasicBlock, line_of: &dyn Fn(rustc_span::Span) -> usize) -> DeadCause {
    let term = body.basic_blocks[from].terminator();
    let row = line_of(term.source_info.span);
    match &term.kind {
        TerminatorKind::FalseEdge { imaginary_target, real_target } if *imaginary_target == to && *real_target != to => DeadCause::Pattern { row },
        _ => DeadCause::Unknown,
    }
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
