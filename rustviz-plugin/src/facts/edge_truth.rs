//! Occurrence facts needed before combining marks on a source row.
use super::*;
use rustc_middle::mir::{Location, RETURN_PLACE};

#[derive(Clone, Debug, Serialize)]
pub(crate) struct ReturnPath {
    #[serde(skip)]
    pub at: Location,
    pub row: usize,
    pub leg: String,
    #[serde(skip)]
    pub arguments: BTreeSet<Option<Local>>,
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
            for sample in facts.legs.samples.iter().filter(|s| s.output == SegmentPoint::After(at)) {
                out.push(ReturnPath { at, row: sample.row, leg: leg_label(&sample.leg), arguments: arguments.clone() });
            }
        }
    }
    out
}

/// A local interval of loan liveness can end before the same loan is needed
/// again at a reachable join. That is not permission to mutate its lender
/// *past that join*: the carrier's single lifetime constrains it there.
/// The gap itself can permit a mutation. Stop at reissuance so
/// the next loop iteration's loan cannot masquerade as this occurrence.
pub(super) fn continuations(body: &Body<'_>, facts: &BodyFacts) -> BTreeMap<(usize, Occurrence), Vec<EndPlace>> {
    let mut out = BTreeMap::new();
    for ev in facts.rows.iter().flat_map(|r| &r.facts) {
        let Fact::BorrowEnd { loan, .. } = ev.fact else { continue };
        let Some(info) = facts.loans.iter().find(|l| l.loan == loan && l.source == "borrow") else { continue };
        let Some(start) = ev.occurrence.successor.filter(|_| ev.occurrence.exit.is_none()) else { continue };
        let mut pending = vec![start];
        let mut seen = BTreeSet::new();
        let mut holders = BTreeSet::new();
        while let Some(at) = pending.pop() {
            if Some(at) == info.issue || !seen.insert(at) || body[at.block].is_cleanup { continue; }
            let point = SegmentPoint::Before(at);
            if let Some(state) = facts.row_plan_points.get(&point).or_else(|| facts.segment_points.get(&point)) {
                if state.lent.values().flatten().any(|l| l.loan == loan) {
                    for (name, loans) in &state.holds {
                        if !loans.contains(&loan) { continue; }
                        let Some(Some(local)) = state.locals.get(name) else { continue };
                        // Whole carrier identity, not a display-name projection.
                        if facts.bindings.locals.get(local) == Some(name) {
                            holders.insert(EndPlace { local: local.index(), projection: Vec::new(), name: name.clone() });
                        }
                    }
                    // The first returning restriction on this path is enough.
                    continue;
                }
            }
            let data = &body[at.block];
            if at.statement_index < data.statements.len() {
                pending.push(at.successor_within_block());
            } else {
                match data.terminator().kind {
                    TerminatorKind::FalseEdge { real_target, .. } | TerminatorKind::FalseUnwind { real_target, .. } => pending.push(real_target.start_location()),
                    _ => pending.extend(data.terminator().successors().map(|b| b.start_location())),
                }
            }
        }
        if !holders.is_empty() { out.insert((loan, ev.occurrence), holders.into_iter().collect()); }
    }
    out
}
