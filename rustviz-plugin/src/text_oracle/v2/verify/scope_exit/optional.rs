//! A later let in an && chain need not run. At a shared closing
//! brace every normal exit of the binding can be accounted for even
//! though another path reaches the same continuation without it.
use super::*;
use rustc_hir::{
    self as hir,
    intravisit::{self, Visitor},
};
use rustc_span::Span;

struct Prefix {
    store: Span,
    terms: Vec<Span>,
}

impl<'tcx> Visitor<'tcx> for Prefix {
    fn visit_expr(&mut self, expr: &'tcx hir::Expr<'tcx>) {
        use hir::ExprKind::{Binary, Let};
        if let Binary(op, lhs, rhs) = expr.kind {
            if let (hir::BinOpKind::And, Let(binding)) = (op.node, rhs.kind) {
                if !binding.pat.span.from_expansion() && binding.pat.span.contains(self.store) {
                    self.terms.push(lhs.span);
                }
            }
        }
        intravisit::walk_expr(self, expr);
    }
}

// Do not cross the next test of a loop, unwind into cleanup or
// count an imaginary edge as a route around the assignment.
fn visit(mir: &Body<'_>, start: BasicBlock, avoid: &[BasicBlock]) -> BTreeSet<BasicBlock> {
    let mut work = vec![start];
    let mut seen = BTreeSet::new();
    while let Some(b) = work.pop() {
        if avoid.contains(&b) || mir[b].is_cleanup || !seen.insert(b) {
            continue;
        }
        let term = mir[b].terminator();
        match term.kind {
            TerminatorKind::FalseEdge { real_target, .. }
            | TerminatorKind::FalseUnwind { real_target, .. } => work.push(real_target),
            _ => work.extend(term.successors()),
        }
    }
    seen
}

pub(in super::super) fn bypass(
    tcx: TyCtxt<'_>,
    mir: &Body<'_>,
    local: Local,
    ends: &BTreeSet<Location>,
) -> Option<(Location, Location, BasicBlock)> {
    let (write, _) = condition::assignment(mir, local)?;
    let store = mir.source_info(write).span;
    if store.is_dummy() || store.from_expansion() {
        return None;
    }
    let mut scope = Prefix {
        store,
        terms: Vec::new(),
    };
    scope.visit_body(tcx.hir_maybe_body_owned_by(mir.source.def_id().as_local()?)?);
    let [prefix] = scope.terms.as_slice() else {
        return None;
    };
    let dom = mir.basic_blocks.dominators();
    for (block, data) in mir.basic_blocks.iter_enumerated() {
        let term = data.terminator();
        let TerminatorKind::SwitchInt { targets, .. } = &term.kind else {
            continue;
        };
        if data.is_cleanup
            || !prefix.contains(term.source_info.span)
            || !dom.dominates(block, write.block)
        {
            continue;
        }
        let [a, b] = targets.all_targets() else {
            continue;
        };
        if a == b || !visit(mir, START_BLOCK, &[write.block]).contains(&block) {
            continue;
        }
        let from_store = visit(mir, write.block, &[block]);
        if !ends.iter().all(|end| from_store.contains(&end.block)) {
            continue;
        }
        for (yes, no) in [(*a, *b), (*b, *a)] {
            if !visit(mir, yes, &[block]).contains(&write.block) {
                continue;
            }
            let other = visit(mir, no, &[block]);
            if other.contains(&write.block) || ends.iter().any(|x| other.contains(&x.block)) {
                continue;
            }
            if ends
                .iter()
                .any(|end| !visit(mir, end.block, &[block, write.block]).is_disjoint(&other))
            {
                return Some((
                    write,
                    Location {
                        block,
                        statement_index: data.statements.len(),
                    },
                    no,
                ));
            }
        }
    }
    None
}
