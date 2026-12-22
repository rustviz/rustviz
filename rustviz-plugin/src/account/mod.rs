//! Trial (j5923): one ordered account per path, every text a slice of it.
//! `RV3_ACCOUNT=1` writes the trial's text of each mark beside today's into
//! the file `RV3_ACCOUNT_OUT`. The figure itself isn't changed.
//!
//! `paths`: which test an event depends on, and how that test is named.
//! `say`: the grammar. One sentence form per kind of event or state.
//! `page`: joins marks to events and writes the page.
use crate::facts::{SourceArm, BodyFacts, Ev, PlaceId, State};
use rustc_middle::mir::{Body, Location};
use rustc_middle::ty::TyCtxt;
use std::collections::BTreeMap;

mod page;
mod paths;
mod say;
pub(crate) use page::write;

pub(crate) fn enabled() -> bool {
    std::env::var_os("RV3_ACCOUNT").is_some_and(|v| v == "1")
}

/// One thing that happens, with its place in the graph.
pub(crate) struct Event<'a> {
    pub ev: &'a Ev,
    pub row: usize,
    /// The tests that decide whether it happens, outer first, without those
    /// every way to this row has passed.
    pub path: Vec<SourceArm>,
    pub order: (usize, usize, u8),
}

/// One function's account.
pub(crate) struct Account<'a, 'tcx> {
    pub tcx: TyCtxt<'tcx>,
    pub body: &'a Body<'tcx>,
    pub facts: &'a BodyFacts,
    /// Source row -> the line number the page prints.
    pub printed: BTreeMap<usize, usize>,
    pub required: BTreeMap<rustc_middle::mir::BasicBlock, Vec<SourceArm>>,
    pub events: Vec<Event<'a>>,
    /// Statements left out because their path has no short name.
    pub unnamed: std::cell::Cell<usize>,
}

impl<'a, 'tcx> Account<'a, 'tcx> {
    pub fn new(tcx: TyCtxt<'tcx>, body: &'a Body<'tcx>, facts: &'a BodyFacts, printed: BTreeMap<usize, usize>) -> Self {
        let mut a = Self { tcx, body, facts, printed, required: facts.required_arms(body), events: vec![], unnamed: Default::default() };
        let shared = a.row_arms();
        for row in &facts.rows {
            for ev in &row.facts {
                // What unwinding does isn't told; what never runs has its own sentence.
                if ev.drop_route == crate::facts::DropRoute::Unwind || facts.dead_blocks.contains(&ev.occurrence.at.block) { continue; }
                let mut path = a.arms_of(ev);
                if let Some(common) = shared.get(&row.line) { path.retain(|x| !common.contains(x)); }
                let mut order = ev.order;
                // A two-phase borrow counts from the call on, after the arguments.
                if let crate::facts::Fact::Borrow { loan, .. } = ev.fact {
                    if let Some(at) = facts.activation_sites.get(&loan).filter(|at| at.block == ev.occurrence.at.block) {
                        order.1 = order.1.max(at.statement_index);
                    }
                }
                a.events.push(Event { ev, row: row.line, path, order });
            }
        }
        a.events.sort_by_key(|e| (e.row, e.order));
        a
    }

    /// The state at a point of the graph, if the fact layer sampled it.
    pub fn state_at(&self, at: crate::facts::SegmentPoint) -> Option<&'a State> {
        self.facts.row_plan_points.get(&at).or_else(|| self.facts.segment_points.get(&at))
    }

    /// The state just after an event, on its own way on.
    pub fn after(&self, e: &Event<'_>) -> Option<&'a State> {
        use crate::facts::SegmentPoint::*;
        let at = e.ev.occurrence.at;
        if let Some(to) = e.ev.occurrence.successor {
            if let Some(s) = self.state_at(Edge { from: at, to }).or_else(|| self.state_at(Before(to))) { return Some(s); }
        }
        self.state_at(After(at)).or_else(|| {
            let row = self.facts.rows.iter().find(|r| r.line == e.row)?;
            (row.arms.is_empty() && e.path.is_empty()).then_some(&row.after)
        })
    }

    pub fn line(&self, row: usize) -> Option<usize> { self.printed.get(&row).copied() }

    /// Every way on from `from` passes one of `to` (normal ways only).
    pub fn reaches_always(&self, from: Location, to: &[Location]) -> bool {
        let mut work = vec![from];
        let mut seen = std::collections::BTreeSet::new();
        while let Some(l) = work.pop() {
            if !seen.insert(l) { continue; }
            if to.iter().any(|t| t.block == l.block && t.statement_index >= l.statement_index) { continue; }
            let next = crate::facts::graph::executable(self.body, l.block);
            if next.is_empty() { return false; }
            work.extend(next.into_iter().map(|b| b.start_location()));
        }
        true
    }

    pub fn ty(&self, p: &PlaceId) -> Option<rustc_middle::ty::Ty<'tcx>> {
        crate::facts::draw_model::transient_ty(self.tcx, self.body, p)
    }
}
