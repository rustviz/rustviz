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
        let mut total = Self::ONE;
        total.visit_body(tcx.hir_body_owned_by(r.def));
        total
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

    fn value(e: Option<&hir::Expr<'_>>) -> Self {
        let mut total = Self::ONE;
        if let Some(e) = e {
            total.visit_expr(e);
        }
        total
    }

    // Push the two suffix counts backwards down the HIR. Width
    // belongs only to the test, never to either continuation.
    fn test(e: &hir::Expr<'_>, yes: usize, no: usize) -> Self {
        use hir::BinOpKind::{And, Or};
        match e.kind {
            E::Unary(hir::UnOp::Not, arg) => Self::test(arg, no, yes),
            E::Binary(op, l, r) if matches!(op.node, And | Or) => {
                let right = Self::test(r, yes, no);
                let mut left = if op.node == And {
                    Self::test(l, right.ways, no)
                } else {
                    Self::test(l, yes, right.ways)
                };
                let bypass = if op.node == And { no } else { yes };
                left.lanes = left
                    .lanes
                    .max(right.lanes.saturating_add(usize::from(bypass > 0)));
                left
            }
            _ => {
                let mut leaf = Self::value(Some(e));
                leaf.ways = leaf.ways.saturating_mul(yes.saturating_add(no));
                leaf
            }
        }
    }
}

impl<'tcx> Visitor<'tcx> for Extent {
    fn visit_expr(&mut self, e: &'tcx hir::Expr<'tcx>) {
        // Only the written inputs of a checked expansion can branch.
        if e.span.from_expansion() {
            if let Some(input) = crate::steps::expansion::assertion_input(e) {
                let passed = Self::test(input, 1, 0);
                self.ways = self.ways.saturating_mul(passed.ways);
                self.lanes = self.lanes.max(passed.lanes);
                return;
            }
            crate::steps::expansion::visit_written_inputs(e, self);
            return;
        }
        let mut split = Self::default();
        match e.kind {
            E::If(test, yes, no) => {
                let first = Self::value(Some(yes));
                let second = Self::value(no);
                split = Self::test(test, first.ways, second.ways);
                split.lanes = split.lanes.max(first.lanes.saturating_add(second.lanes));
            }
            E::Binary(op, l, r) if matches!(op.node, hir::BinOpKind::And | hir::BinOpKind::Or) => {
                let right = Self::value(Some(r));
                split = if op.node == hir::BinOpKind::And {
                    Self::test(l, right.ways, 1)
                } else {
                    Self::test(l, 1, right.ways)
                };
                split.lanes = split.lanes.max(right.lanes.saturating_add(1));
            }
            E::Match(subject, arms, hir::MatchSource::Normal) => {
                self.visit_expr(subject);
                for a in arms {
                    let arm = Self::value(Some(a.body));
                    split.ways = split.ways.saturating_add(arm.ways);
                    split.lanes = split.lanes.saturating_add(arm.lanes);
                }
            }
            _ => return intravisit::walk_expr(self, e),
        }
        self.ways = self.ways.saturating_mul(split.ways);
        self.lanes = self.lanes.max(split.lanes);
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
