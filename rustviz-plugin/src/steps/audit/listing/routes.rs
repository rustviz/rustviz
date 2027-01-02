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
    stopped: usize,
    breaks: usize,
}

impl Extent {
    const ONE: Self = Self {
        ways: 1,
        lanes: 1,
        stopped: 0,
        breaks: 0,
    };
    pub(super) fn of(tcx: TyCtxt<'_>, r: &Record) -> Self {
        let mut total = Self::ONE;
        total.visit_body(tcx.hir_body_owned_by(r.def));
        total.ways = total.ways.saturating_add(total.stopped);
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

    fn branch<'tcx>(&mut self, arm: Option<&'tcx hir::Expr<'tcx>>) {
        let mut here = Self::ONE;
        if let Some(e) = arm {
            here.visit_expr(e)
        }
        self.stopped = self.stopped.saturating_add(here.stopped);
        self.breaks = self.breaks.saturating_add(here.breaks);
        self.ways = self.ways.saturating_add(here.ways);
        self.lanes = self.lanes.saturating_add(here.lanes);
    }
}

impl<'tcx> Visitor<'tcx> for Extent {
    fn visit_expr(&mut self, e: &'tcx hir::Expr<'tcx>) {
        if let Some(p) = crate::steps::loops::compiler::items::parts(e) {
            // Count the entry, successful visits and exhaustion
            // separately even when the range is statically empty.
            let mut body = Self::ONE;
            body.visit_expr(p.body);
            self.stopped = self
                .stopped
                .saturating_add(self.ways)
                .saturating_add(body.ways)
                .saturating_add(body.stopped);
            self.ways = body.breaks.saturating_add(1);
            self.lanes = self.lanes.max(body.lanes);
            return;
        }
        // A checked expansion contributes one continuation.
        if e.span.from_expansion() {
            return;
        }
        let mut split = Self::default();
        match e.kind {
            E::Continue(_) => {
                self.stopped = self.stopped.saturating_add(self.ways);
                self.ways = 0;
                return;
            }
            E::Break(_, None) => {
                self.breaks = self.breaks.saturating_add(self.ways);
                self.ways = 0;
                return;
            }
            E::Loop(block, _, hir::LoopSource::Loop, _) => {
                let mut round = Self::ONE;
                round.visit_block(block);
                self.stopped = self
                    .stopped
                    .saturating_add(self.ways)
                    .saturating_add(round.ways)
                    .saturating_add(round.stopped);
                self.ways = round.breaks;
                self.lanes = self.lanes.max(round.lanes);
                return;
            }
            E::Loop(block, _, hir::LoopSource::While, _) => {
                if let Some(hir::Expr {
                    kind: E::If(test, yes, _),
                    ..
                }) = block.expr
                {
                    let mut round = Self::ONE;
                    round.visit_expr(test);
                    round.visit_expr(yes);
                    self.stopped = self
                        .stopped
                        .saturating_add(self.ways)
                        .saturating_add(round.ways)
                        .saturating_add(round.stopped);
                    self.ways = round.breaks.saturating_add(1);
                    self.lanes = self.lanes.max(round.lanes);
                }
                return;
            }
            E::If(test, yes, no) => {
                self.visit_expr(test);
                split.branch(Some(yes));
                split.branch(no);
            }
            E::Match(subject, arms, hir::MatchSource::Normal) => {
                self.visit_expr(subject);
                for a in arms {
                    split.branch(Some(a.body))
                }
            }
            _ => return intravisit::walk_expr(self, e),
        }
        self.breaks = self
            .breaks
            .saturating_add(self.ways.saturating_mul(split.breaks));
        self.stopped = self
            .stopped
            .saturating_add(self.ways.saturating_mul(split.stopped));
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
    let mut total = usize::from(matches!(
        b[mir::START_BLOCK].terminator().kind,
        T::FalseUnwind { .. }
    ));
    for &id in b.basic_blocks.reverse_postorder() {
        if b[id].is_cleanup {
            continue;
        }
        ensure!(done.insert(id), "repeated block");
        let count = if matches!(b[id].terminator().kind, T::FalseUnwind { .. }) {
            1
        } else {
            counts[id.index()]
        };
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
            if matches!(b[next].terminator().kind, T::FalseUnwind { .. }) {
                total = total.saturating_add(count);
                continue;
            }
            ensure!(!done.contains(&next), "cycle while counting routes");
            let dest = &mut counts[next.index()];
            *dest = dest.saturating_add(count);
        }
    }
    Ok(total)
}
