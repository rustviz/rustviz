//! A failed let chain and the successful body's end can share
//! one closing brace. Locate the binding, the remaining conjunctions,
//! and the consuming use in the body before labelling either exit.
use super::*;
use crate::row_space::RowOf;
use rustc_hir::{self as hir, ExprKind};
use rustc_span::Span;

fn parts<'h>(e: &'h hir::Expr<'h>, out: &mut Vec<&'h hir::Expr<'h>>) {
    match e.kind {
        ExprKind::Binary(op, a, b) if op.node == hir::BinOpKind::And => {
            parts(a, out);
            parts(b, out);
        }
        ExprKind::DropTemps(x) => parts(x, out),
        _ => out.push(e),
    }
}

impl Compiler<'_, '_> {
    fn remaining_tests(&self, local: Local, bind: Location, used: Location) -> Option<Vec<Span>> {
        let decl = self.mir.local_decls[local].source_info.span;
        let value = self.mir.source_info(bind).span;
        let target = self.mir.source_info(used).span;
        if [decl, target, value]
            .iter()
            .any(|s| s.is_dummy() || s.is_empty() || s.from_expansion())
        {
            return None;
        }
        let mut found = None;
        for &id in &self.extents.conjunctions {
            let hir::Node::Expr(e) = self.tcx.hir_node(id) else {
                continue;
            };
            let ExprKind::If(cond, yes, _) = e.kind else {
                continue;
            };
            if !yes.span.contains(target) || !cond.span.contains(decl) {
                continue;
            }
            let mut tests = Vec::new();
            parts(cond, &mut tests);
            for (n, term) in tests.iter().enumerate() {
                let ExprKind::Let(binding) = term.kind else {
                    continue;
                };
                if !binding.pat.span.contains(decl)
                    || !binding.pat.span.contains(value)
                    || n + 1 == tests.len()
                {
                    continue;
                }
                if found.is_some() || tests[n..].iter().any(|e| e.span.from_expansion()) {
                    return None;
                }
                found = Some(tests[n + 1..].iter().map(|e| e.span).collect());
            }
        }
        found
    }

    // Walk only to the first switch, failure drop or consuming use.
    // In particular, never cross a storage end into the next iteration.
    fn chain_step(
        &self,
        mut at: Location,
        local: Local,
        failed: Location,
        used: Location,
    ) -> Option<Location> {
        let mut seen = BTreeSet::new();
        while seen.insert(at) {
            if at == used
                || at == failed
                || matches!(self.term(at), Some(TerminatorKind::SwitchInt { .. }))
            {
                return Some(at);
            }
            if self.uses.storage.contains(&(local, at))
                || matches!(self.term(at), Some(TerminatorKind::Drop { place, .. }) if place.local == local)
            {
                return None;
            }
            let mut next = self
                .next
                .get(&at)?
                .iter()
                .copied()
                .filter(|&t| self.real_edge(at, t) && !self.mir[t.block].is_cleanup);
            let one = next.next()?;
            if next.next().is_some() {
                return None;
            }
            at = one;
        }
        None
    }

    fn chain_exits(
        &self,
        local: Local,
        failed: Location,
        used: Location,
        end: Location,
    ) -> Option<(Location, Vec<(Location, Location)>)> {
        let &[bind] = self.definitions.get(&local)?.as_slice() else {
            return None;
        };
        let (lhs, _) = self.assignment(bind)?;
        let (_, Rvalue::Use(Operand::Move(src))) = self.assignment(used)? else {
            return None;
        };
        if lhs.as_local() != Some(local)
            || src.as_local() != Some(local)
            || !matches!(self.term(failed),Some(TerminatorKind::Drop { place, replace:false, .. })
                if place.as_local()==Some(local))
            || !scope_exit::storage_ends(self.mir, local).contains(&end)
            || !self
                .mir
                .source_info(failed)
                .span
                .source_equal(self.mir.source_info(end).span)
            || !self.setup_dominates(bind, failed)
            || !self.setup_dominates(bind, used)
            || !self.setup_dominates(used, end)
        {
            return None;
        }
        let tests = self.remaining_tests(local, bind, used)?;
        let step = |p| self.chain_step(p, local, failed, used);
        let mut at = step(bind)?;
        let mut rejected = Vec::new();
        for span in tests {
            let TerminatorKind::SwitchInt { targets, .. } = self.term(at)? else {
                return None;
            };
            let &[a, b] = targets.all_targets() else {
                return None;
            };
            let [a, b] = [a, b].map(|block| block.start_location());
            let test = self.mir.source_info(at).span;
            if test.is_dummy()
                || test.is_empty()
                || !span.contains(test)
                || !self.real_edge(at, a)
                || !self.real_edge(at, b)
                || a == b
            {
                return None;
            }
            at = match (step(a)?, step(b)?) {
                (u, v) if u == failed && v != failed => {
                    rejected.push((at, a));
                    v
                }
                (u, v) if v == failed && u != failed => {
                    rejected.push((at, b));
                    u
                }
                _ => return None,
            };
        }
        (at == used && !rejected.is_empty()).then_some((bind, rejected))
    }
}

impl<'tcx> State<'_, 'tcx> {
    pub(in super::super) fn condition_exits(
        &mut self,
        c: &Compiler<'_, 'tcx>,
        out: &mut [Proven],
        rows: &marks::Rows,
    ) {
        if c.extents.conjunctions.is_empty() {
            return;
        }
        let mut moves = BTreeMap::<Local, Vec<_>>::new();
        let mut ends = BTreeMap::<_, Vec<_>>::new();
        let mut drops = Vec::new();
        for (i, p) in out.iter().enumerate() {
            let MarkWitness::Point(Cut::At(at)) = p.domain.witness else {
                continue;
            };
            if p.capture.is_some()
                || p.expansion.is_some()
                || p.approach.is_some()
                || p.departure.is_some()
                || p.contrast.is_some()
                || p.both.is_some()
                || !p.execution.early_exits.is_empty()
                || p.execution.phrase.is_some()
            {
                continue;
            }
            match &p.fact {
                Fact::Consumed { source, .. } if source.id.projection.is_empty() => {
                    moves.entry(source.id.local).or_default().push((i, at))
                }
                Fact::StorageEnd {
                    place,
                    parameter: false,
                    initialized: Some(true),
                } if place.id.projection.is_empty()
                    && templates::prefix(p).is_none_or(|s| s == "On this path, ") =>
                {
                    ends.entry(place.id.local).or_default().push((i, at));
                }
                Fact::Drop {
                    place,
                    decision: DropDecision::Direct,
                    exit: None,
                    temporary: false,
                    flag: false,
                    scope_resource: Some(true),
                    ..
                } if place.id.projection.is_empty()
                    && templates::prefix(p).is_none_or(|s| s == "On this path, ") =>
                {
                    drops.push((i, at, place.id.local));
                }
                _ => {}
            }
        }
        for (i, drop, local) in drops {
            let (Some(&[(j, moved)]), Some(&[(k, end)])) = (
                moves.get(&local).map(Vec::as_slice),
                ends.get(&local).map(Vec::as_slice),
            ) else {
                continue;
            };
            let Some((bind, rejected)) = c.chain_exits(local, drop, moved, end) else {
                continue;
            };
            let Some(&(line, _)) = rows.get(&c.tcx.row_of(c.mir.source_info(moved).span).0) else {
                continue;
            };
            // Require the exact opposite states of the whole value.
            // The second MIR drop after the move may have no effect.
            let Some(paths) = self.field_paths(Place::from(local)) else {
                continue;
            };
            self.seek(drop, false);
            if !paths
                .iter()
                .all(|&p| self.init.get().contains(p) && !self.uninit.get().contains(p))
            {
                continue;
            }
            self.seek(moved, true);
            if !paths
                .iter()
                .all(|&p| !self.init.get().contains(p) && self.uninit.get().contains(p))
            {
                continue;
            }
            let proof=format!("; binding {bind:?}, later tests failing via {rejected:?} drop at {drop:?}, body move at {moved:?}, storage ends {end:?}");
            for (id, step) in [
                (i, ChainStep::Failed),
                (j, ChainStep::Moved),
                (k, ChainStep::LeftAfterMove(line)),
            ] {
                let p = &mut out[id];
                if templates::prefix(p).is_none_or(|s| s == "On this path, ") {
                    p.execution.chain_step = Some(step);
                    p.evidence.push_str(&proof);
                }
            }
        }
    }
}
