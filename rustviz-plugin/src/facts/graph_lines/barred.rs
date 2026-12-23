//! Where a variable holds a value and rustc would still refuse any use of it:
//! the value borrows something that was moved, dropped or changed meanwhile.
//!
//! This is the borrow check itself, asked with one more use. A use makes its
//! variable live from where it got its value, so every loan that can flow
//! into it (rustc's `subset`) goes on as long. If something on the way
//! conflicts with such a loan (`loan_invalidated_at`), rustc refuses the use.
//! Walked forwards, per variable and loan: from where rustc lets the loan end,
//! through the conflict, to where the variable gets a new value or ends.
use crate::facts::graph::View;
use rustc_borrowck::consumers::{BodyWithBorrowckFacts, Borrows, RichLocation};
use rustc_middle::mir::{Body, Local, Location, StatementKind, TerminatorKind};
use rustc_middle::ty::TyCtxt;
use rustc_mir_dataflow::Analysis;
use std::collections::{BTreeMap, BTreeSet};

/// The points after which no use of a variable is accepted any more, asked
/// after the point's own effect: each with the loans the variable holds that
/// refuse it, and what came in their way.
pub(super) type Barred = BTreeMap<Local, BTreeMap<Location, BTreeSet<(usize, Location)>>>;

fn next(body: &Body<'_>, at: Location) -> Vec<Location> {
    let data = &body[at.block];
    if at.statement_index < data.statements.len() { return vec![at.successor_within_block()]; }
    View::CheckedNormal.successors(body, at.block).into_iter().map(|b| b.start_location()).collect()
}

/// The origins in each variable's type.
pub(super) fn origins(bwf: &BodyWithBorrowckFacts<'_>, variables: &BTreeSet<Local>) -> BTreeMap<Local, BTreeSet<usize>> {
    let mut origins: BTreeMap<Local, BTreeSet<usize>> = BTreeMap::new();
    for &(l, o) in bwf.input_facts.iter().flat_map(|f| &f.use_of_var_derefs_origin) { if variables.contains(&l) { origins.entry(l).or_default().insert(o.as_usize()); } }
    origins
}

/// Which origins flow into which.
pub(super) fn flows(bwf: &BodyWithBorrowckFacts<'_>) -> BTreeMap<usize, BTreeSet<usize>> {
    let mut flows: BTreeMap<usize, BTreeSet<usize>> = BTreeMap::new();
    for (from, to) in bwf.input_facts.iter().flat_map(|f| crate::loan_flow::anywhere(&f.subset_base)) { flows.entry(from.as_usize()).or_default().insert(to.as_usize()); }
    flows
}

/// The origins a loan made with one can flow into.
pub(super) fn reached(flows: &BTreeMap<usize, BTreeSet<usize>>, from: usize) -> BTreeSet<usize> {
    let mut reached = BTreeSet::new();
    let mut work = vec![from];
    while let Some(o) = work.pop() { if reached.insert(o) { work.extend(flows.get(&o).into_iter().flatten()); } }
    reached
}

/// Per loan, where rustc lets it end though nothing happened to it: the last
/// point it is live at, and the one after that. And the loans live at each point.
#[allow(clippy::type_complexity)]
pub(super) fn live_ends<'tcx>(tcx: TyCtxt<'tcx>, bwf: &BodyWithBorrowckFacts<'tcx>) -> (BTreeMap<usize, BTreeSet<(Location, Location)>>, BTreeMap<Location, BTreeSet<usize>>) {
    let mut live = BTreeMap::new();
    let body = &bwf.body;
    let mut on = Borrows::new(tcx, body, &bwf.region_inference_context, &bwf.borrow_set).iterate_to_fixpoint(tcx, body, None).into_results_cursor(body);
    let mut ends: BTreeMap<usize, BTreeSet<(Location, Location)>> = BTreeMap::new();
    for (block, data) in body.basic_blocks.iter_enumerated().filter(|(_, d)| !d.is_cleanup) {
        for statement_index in 0..=data.statements.len() {
            let p = Location { block, statement_index };
            on.seek_after_primary_effect(p);
            let after: BTreeSet<usize> = on.get().iter().map(|l| l.index()).collect();
            if after.is_empty() { continue; }
            for q in next(body, p) {
                on.seek_before_primary_effect(q);
                let still: BTreeSet<usize> = on.get().iter().map(|l| l.index()).collect();
                for &l in after.difference(&still) { ends.entry(l).or_default().insert((p, q)); }
                live.insert(q, still);
            }
        }
    }
    (ends, live)
}

pub(super) fn barred<'tcx>(tcx: TyCtxt<'tcx>, bwf: &BodyWithBorrowckFacts<'tcx>, variables: &BTreeSet<Local>) -> Barred {
    let mut out = Barred::new();
    let (Some(facts), Some(table)) = (bwf.input_facts.as_ref(), bwf.location_table.as_ref()) else { return out };
    let body = &bwf.body;
    let at = |p| match table.to_rich_location(p) { RichLocation::Start(l) | RichLocation::Mid(l) => l };

    // Which loans can flow into which variable's type.
    let origins = origins(bwf, variables);
    if origins.is_empty() { return out; }
    let mut conflicts: BTreeSet<(usize, Location)> = BTreeSet::new();
    for &(p, loan) in &facts.loan_invalidated_at { conflicts.insert((loan.index(), at(p))); }
    let mut killed: BTreeSet<(usize, Location)> = BTreeSet::new();
    for &(loan, p) in &facts.loan_killed_at { killed.insert((loan.index(), at(p))); }
    // Where a variable gets a new value, or its storage ends.
    let mut renewed: BTreeSet<(Local, Location)> = BTreeSet::new();
    for (block, data) in body.basic_blocks.iter_enumerated() {
        for (statement_index, s) in data.statements.iter().enumerate() {
            let l = match &s.kind { StatementKind::Assign(a) => a.0.as_local(), StatementKind::StorageDead(l) => Some(*l), _ => None };
            if let Some(l) = l { renewed.insert((l, Location { block, statement_index })); }
        }
        if let TerminatorKind::Call { destination, .. } = &data.terminator().kind {
            if let Some(l) = destination.as_local() { renewed.insert((l, body.terminator_loc(block))); }
        }
    }

    let (ends, _) = live_ends(tcx, bwf);
    let flows = flows(bwf);

    for (&loan, from) in &ends {
        let reached = reached(&flows, bwf.borrow_set.location_map()[loan].region().as_usize());
        for (&variable, own) in &origins {
            if own.is_disjoint(&reached) { continue; }
            let mut seen: BTreeSet<(Location, Option<Location>)> = BTreeSet::new();
            let mut work: Vec<(Location, Option<Location>)> = from.iter().map(|&(_, p)| (p, None)).collect();
            while let Some((p, mut refused)) = work.pop() {
                if !seen.insert((p, refused)) { continue; }
                if refused.is_none() && conflicts.contains(&(loan, p)) { refused = Some(p); }
                if renewed.contains(&(variable, p)) || refused.is_none() && killed.contains(&(loan, p)) { continue; }
                if let Some(by) = refused { out.entry(variable).or_default().entry(p).or_default().insert((loan, by)); }
                work.extend(next(body, p).into_iter().map(|q| (q, refused)));
            }
        }
    }
    out
}
