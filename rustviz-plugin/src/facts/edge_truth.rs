//! Occurrence facts needed before combining marks on a source row.
use crate::facts::draw_model::Leg;
use super::*;
use rustc_middle::mir::{Location, RETURN_PLACE};

#[derive(Clone, Debug, Serialize)]
pub(crate) struct ReturnPath {
    #[serde(skip)]
    pub at: Location,
    pub row: usize,
    pub leg: Leg,
    #[serde(skip)]
    pub arguments: BTreeSet<Option<Local>>,
    /// agg4: the path is the store's own sample's, not the block's next
    /// sample's (`returns`' fallback). Only a path of its own qualifies a
    /// return arrow's title; the fallback's leg can be a loop's exit, which
    /// has no words ("On this control-flow path").
    #[serde(skip)]
    pub own: bool,
}

pub(super) fn returns<'tcx>(tcx: TyCtxt<'tcx>, body: &Body<'tcx>, facts: &BodyFacts) -> Vec<ReturnPath> {
    let mut out = Vec::new();
    for (bb, data) in body.basic_blocks.iter_enumerated() {
        if data.is_cleanup { continue; }
        for (i, statement) in data.statements.iter().enumerate() {
            let StatementKind::Assign(a) = &statement.kind else { continue };
            if a.0.as_local() != Some(RETURN_PLACE) { continue; }
            let at = Location { block: bb, statement_index: i };
            let Some(arguments) = super::super::call_relationships::return_arguments(tcx, body, Some(statement.source_info.span)) else { continue };
            let own: Vec<_> = facts.legs.samples.iter().filter(|s| s.output == SegmentPoint::After(at)).collect();
            // (agg4, TIED-UNRETURNED: a store into `_0` that touches no
            // drawn place has no sample of its own, `_0 = &(*_4)` of a
            // literal, or of a call's result `&self.s` as `&str`. Its path
            // is that of the block's next sample after it: the same block
            // runs on the same leg.)
            let later = || facts.legs.samples.iter().filter(|s| match s.output {
                SegmentPoint::Before(l) | SegmentPoint::After(l) => l.block == bb && l.statement_index > i,
                SegmentPoint::Edge { from, .. } => from.block == bb,
            }).min_by_key(|s| match s.output {
                SegmentPoint::Before(l) => (l.statement_index, 0),
                SegmentPoint::After(l) => (l.statement_index, 1),
                SegmentPoint::Edge { from, .. } => (from.statement_index, 2),
            }).into_iter().collect::<Vec<_>>();
            let mine = !own.is_empty();
            let samples = if mine { own } else { later() };
            for sample in samples {
                // Sample legs can be recorded from the inner arm out.
                // State return paths in enclosing-branch order, retaining
                // the recorded order for unrelated decisions.
                let mut arms = sample.leg.clone();
                arms.sort_by_key(|arm| tcx.hir_parent_id_iter(arm.branch)
                    .filter(|id| sample.leg.iter().any(|a| a.branch == *id)).count());
                out.push(ReturnPath { at, row: sample.row, leg: leg_label(&arms), arguments: arguments.clone(), own: mine });
            }
        }
    }
    out
}

/// Where a loan that ends on one path is borrowed again: a local interval
/// of loan liveness can end before a join where another path's interval
/// of the same loan reaches (`if f { c = &y }` with `c = &x` before it:
/// x is usable inside the `if`, and borrowed again after the join). The
/// carriers that hold the loan there and the first points where it is
/// lent again, each a join of this path with one that still carries it.
pub(crate) struct Continuation {
    pub holders: Vec<EndPlace>,
    pub at: Vec<Location>,
}

/// Search from each end's successor for the first points where the same
/// loan is lent again. Stop at its issue: a search that reaches it can
/// meet the loan issued anew (the next pass of a loop, `let r = if .. {
/// &t } else { &s }`), where nothing of this occurrence continues, so the
/// end is an ordinary end.
pub(super) fn continuations(body: &Body<'_>, facts: &BodyFacts) -> BTreeMap<(usize, Occurrence), Continuation> {
    let mut out = BTreeMap::new();
    // (Each location's written-branch join, the first in `joins`' order, as
    // a search of `joins` per visited location found it.)
    let mut joins_at = BTreeMap::new();
    for j in facts.joins.values() { joins_at.entry(j.at).or_insert(&j.state); }
    for ev in facts.rows.iter().flat_map(|r| &r.facts) {
        let Fact::BorrowEnd { loan, .. } = ev.fact else { continue };
        let Some(info) = facts.loans.iter().find(|l| l.loan == loan && l.source == LoanSource::Borrow) else { continue };
        let Some(start) = ev.occurrence.successor.filter(|_| ev.occurrence.exit.is_none()) else { continue };
        let mut pending = vec![(start, None::<Location>)];
        let mut seen = BTreeSet::new();
        let mut holders = BTreeSet::new();
        let mut at_points = BTreeSet::new();
        let mut reissued = false;
        let mut reaches_exit_free = false;
        let lender_cols: BTreeSet<&str> = info.columns.iter()
            .filter_map(|p| facts.column(p).map(|c| c.name.as_str()))
            .collect();
        let state_at = |pt: SegmentPoint| facts.row_plan_points.get(&pt).or_else(|| facts.segment_points.get(&pt));
        let lent_at_start: BTreeSet<usize> = state_at(SegmentPoint::Before(start))
            .map(|s| lender_cols.iter().flat_map(|col| s.lent.get(*col).into_iter().flatten().map(|l| l.loan)).collect())
            .unwrap_or_default();
        let already_lent_on_incoming = |prev: Option<Location>| -> bool {
            let Some(prev) = prev else { return false };
            if lender_cols.is_empty() { return false; }
            // Check the latest sampled point in the incoming block before stepping into the join.
            let st = (0..=prev.statement_index).rev().find_map(|i| {
                let loc = Location { block: prev.block, statement_index: i };
                state_at(SegmentPoint::After(loc)).or_else(|| state_at(SegmentPoint::Before(loc)))
            });
            // Only skip the rejoin if a *new* loan (not already live when `loan`
            // ended at `start`) re-borrowed this place before reaching the join
            // (e.g. `w = first(r)` at the bottom of an `if` arm).
            st.is_some_and(|s| lender_cols.iter().any(|col| {
                s.lent.get(*col).is_some_and(|ls| ls.iter().any(|l|
                    l.loan != loan
                        && !lent_at_start.contains(&l.loan)
                        && (!info.kind.is_exclusive() || l.kind.is_exclusive())))
            }))
        };
        while let Some((at, prev)) = pending.pop() {
            if Some(at) == info.issue { reissued = true; continue; }
            if !seen.insert(at) || body[at.block].is_cleanup { continue; }
            let point = SegmentPoint::Before(at);
            // (A written branch's join first: its state combines the paths
            // that reach it.)
            let join = joins_at.get(&at).copied();
            if let Some(state) = join.or_else(|| facts.row_plan_points.get(&point)).or_else(|| facts.segment_points.get(&point)) {
                if state.lent.values().flatten().any(|l| l.loan == loan) {
                    // If this path already re-borrowed the same place before reaching
                    // the join (e.g. `w = first(r)` at the bottom of an `if` arm), the
                    // join does not make the place "borrowed again" on this path.
                    if already_lent_on_incoming(prev) { continue; }
                    for (name, loans) in &state.holds {
                        if !loans.contains(&loan) { continue; }
                        let Some(Some(local)) = state.locals.get(name) else { continue };
                        // Whole carrier identity, not a display-name projection.
                        if facts.bindings.locals.get(local) == Some(name) {
                            holders.insert(EndPlace { local: local.index(), projection: Vec::new(), name: name.clone(), phrase: None });
                        }
                    }
                    at_points.insert(at);
                    // The first returning restriction on this path is enough.
                    continue;
                }
            }
            let data = &body[at.block];
            if at.statement_index < data.statements.len() {
                pending.push((at.successor_within_block(), Some(at)));
            } else {
                match data.terminator().kind {
                    TerminatorKind::Return => reaches_exit_free = true,
                    TerminatorKind::FalseEdge { real_target, .. } | TerminatorKind::FalseUnwind { real_target, .. } => pending.push((real_target.start_location(), Some(at))),
                    _ => pending.extend(data.terminator().successors().map(|b| (b.start_location(), Some(at)))),
                }
            }
        }
        // Only record a rejoin when every normal path hits a returning
        // restriction or when an actual written-branch join re-restricts the
        // loan: a let-chain / match-guard repoint whose `If` / guarded arm
        // reaches `Return` with the loan dead must not claim "only until the
        // paths join" on the `If` path merely because a failed test enters
        // `else` (which has its own branch-entry join dot).
        if !holders.is_empty() && !reissued
            && (!reaches_exit_free || at_points.iter().any(|p| joins_at.contains_key(p))) {
            out.insert((loan, ev.occurrence), Continuation { holders: holders.into_iter().collect(), at: at_points.into_iter().collect() });
        }
    }
    out
}
