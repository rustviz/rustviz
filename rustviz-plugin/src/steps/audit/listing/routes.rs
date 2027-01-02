//! Independently re-count the ordinary visits, without constructing
//! them. An early size notice can have no completed source or MIR tree.
use super::*;
use rustc_hir::{
    self as hir,
    intravisit::{self, Visitor},
    ExprKind as E,
};
use rustc_middle::mir::{self, TerminatorKind as T};

#[derive(Default)]
pub(super) struct Extent {
    pub ways: usize,
    lanes: usize,
}

impl Extent {
    const ONE: Self = Self { ways: 1, lanes: 1 };
    pub(super) fn of(tcx: TyCtxt<'_>, r: &Record) -> Self {
        let mut count = Scan {
            tcx,
            types: tcx.typeck(r.def),
            total: Self::ONE,
        };
        count.visit_body(tcx.hir_body_owned_by(r.def));
        count.total
    }

    pub(super) fn excess(&self) -> Option<Reason> {
        [("ways", self.ways, 64), ("lanes", self.lanes, 8)]
            .into_iter()
            .find(|&(_, n, b)| n > b)
            .map(|(dimension, measured, limit)| Reason::Budget {
                ways: self.ways,
                dimension,
                measured,
                limit,
            })
    }
}
struct Scan<'tcx> {
    tcx: TyCtxt<'tcx>,
    types: &'tcx rustc_middle::ty::TypeckResults<'tcx>,
    total: Extent,
}

impl<'tcx> Visitor<'tcx> for Scan<'tcx> {
    fn visit_expr(&mut self, e: &'tcx hir::Expr<'tcx>) {
        // A checked expansion contributes one continuation.
        if e.span.from_expansion() {
            return;
        }
        let (test, bodies) = match e.kind {
            E::If(test, yes, no) => (test, vec![Some(yes), no]),
            E::Match(subject, arms, hir::MatchSource::Normal) => {
                (subject, arms.iter().map(|a| Some(a.body)).collect())
            }
            _ => return intravisit::walk_expr(self, e),
        };
        self.visit_expr(test);
        let decisions = super::super::ranges::read(self.tcx, self.types, e);
        let mut split = Extent::default();
        for (i, body) in bodies.into_iter().enumerate() {
            let mut branch = Self {
                tcx: self.tcx,
                types: self.types,
                total: Extent::ONE,
            };
            if let Some(b) = body {
                branch.visit_expr(b);
            }
            let entries = decisions.as_ref().map_or(1, |m| m.counts[i]);
            split.ways = split
                .ways
                .saturating_add(entries.saturating_mul(branch.total.ways));
            split.lanes = split.lanes.saturating_add(branch.total.lanes);
        }
        self.total.ways = self.total.ways.saturating_mul(split.ways);
        self.total.lanes = self.total.lanes.max(split.lanes);
    }
}

// Count arrivals forward. Count each table entry once even when
// targets coincide. An impossible default has no edge to a return.
pub(super) fn arrivals(b: &mir::Body<'_>) -> Result<usize> {
    let mut counts = vec![0usize; b.basic_blocks.len()];
    let mut done = BTreeSet::new();
    counts[mir::START_BLOCK.index()] = 1;
    let mut total = 0usize;
    for &id in b.basic_blocks.reverse_postorder() {
        if b[id].is_cleanup {
            continue;
        }
        ensure!(done.insert(id), "repeated block");
        let count = counts[id.index()];
        let term = b[id].terminator();
        if let T::Return = term.kind {
            total = total.saturating_add(count);
        }
        for next in term
            .successors()
            .take(if matches!(term.kind, T::FalseEdge { .. }) {
                1
            } else {
                usize::MAX
            })
        {
            if b[next].is_cleanup {
                continue;
            }
            ensure!(!done.contains(&next), "cycle while counting routes");
            let dest = &mut counts[next.index()];
            *dest = dest.saturating_add(count);
        }
    }
    Ok(total)
}
