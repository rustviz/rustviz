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

impl Compiler<'_, '_> {
    // Prove the whole set of endpoints for one binding. Each MIR
    // Drop must end at its own StorageDead of this exact local.
    pub(super) fn chain_tail(&self, local: Local, failure: Location, other: &[Location]) -> Option<()> {
        let drops = scope_exit::direct_drops(self.mir, local);
        let storage = scope_exit::storage_ends(self.mir, local);
        let mut required: BTreeSet<_> = other.iter().copied().collect();
        let TerminatorKind::Drop { target, .. } = self.term(failure)? else {
            return None;
        };
        required.insert(target.start_location());
        if required.len() != other.len() + 1
            || storage != required
            || drops.len() != required.len()
            || !drops.contains(&failure)
        {
            return None;
        }
        for d in drops {
            let TerminatorKind::Drop { target, .. } = self.term(d)? else {
                return None;
            };
            if !required.remove(&target.start_location()) {
                return None;
            }
        }
        required.is_empty().then_some(())
    }

    // A preexisting, specific heading on the successful scope end
    // must not make the failed condition's drop look unconditional.
    // Keep the heading if it names the same two tests as the move.
    fn named_chain_end(
        &self,
        local: Local,
        dropped: (&Proven, Location),
        consumed: (&Proven, Location),
        final_use: (&Proven, Location),
        failures: &[(Location, Location)],
    ) -> Option<()> {
        let (drop, failed) = dropped;
        let (movement, moved) = consumed;
        let (scope, end) = final_use;
        if scope.domain.body != drop.domain.body
            || movement.domain.body != drop.domain.body
            || movement.arm != scope.arm
            || movement.cue != scope.cue
            || templates::prefix(movement) != templates::prefix(scope)
            || !recheck::must_visit(self.mir, moved.block, end.block)
        {
            return None;
        }
        let Cue::Evaluated {
            chain, line: None, ..
        } = scope.cue()?
        else {
            return None;
        };
        let Cue::All(terms) = chain.as_ref() else {
            return None;
        };
        let [_, (a, b, Cue::Boolean { value: true, .. }), (
            x,
            y,
            Cue::Comparison {
                value: true,
                written: Some(_),
                ..
            },
        )] = terms.as_slice()
        else {
            return None;
        };
        let &[first, second] = failures else {
            return None;
        };
        for ((from, no), site, leg) in [(first, a, b), (second, x, y)] {
            let TerminatorKind::SwitchInt { discr, targets } = self.term(from)? else {
                return None;
            };
            let yes = targets.target_for_value(1).start_location();
            if !discr.ty(self.mir, self.tcx).is_bool()
                || *site != format!("{from:?}")
                || *leg != format!("{yes:?}")
                || no != targets.target_for_value(0).start_location()
                || !self.real_edge(from, yes)
                || !self.real_edge(from, no)
                || no == yes
            {
                return None;
            }
        }
        self.chain_tail(local, failed, &[end])
    }

    // Both normal completion and a break happen *after* the move.
    // On a shared brace, name the comparison separating them. Never
    // extend this label across a later pass through the same binding.
    fn split_chain_end(
        &self,
        local: Local,
        failed: Location,
        moved: Location,
        normal: (&Proven, Location),
        proofs: &[Proven],
    ) -> Option<(String, Location, Location, Location)> {
        let (p, end) = normal;
        if p.arm.is_some() || p.cue.is_some() || p.execution.jump.is_some() {
            return None;
        }
        let Fact::StorageEnd { place, .. } = p.fact() else {
            return None;
        };
        let mut jumps = proofs.iter().filter(|q|{
            q.domain.body==p.domain.body &&
            matches!(q.execution.jump,Some((_, "break"))) &&
            matches!(q.fact(),Fact::StorageEnd{place:other,parameter:false,initialized:Some(true)} if other==place)
        });
        let jump = jumps.next()?;
        if jumps.next().is_some()
            || jump.capture.is_some()
            || jump.expansion.is_some()
            || jump.execution.poll.is_some()
            || jump.execution.phrase.is_some()
            || jump.both.is_some()
            || jump.contrast.is_some()
            || !jump.execution.early_exits.is_empty()
        {
            return None;
        }
        let MarkWitness::Point(Cut::At(exit)) = jump.domain.witness else {
            return None;
        };
        if !self
            .mir
            .source_info(end)
            .span
            .source_equal(self.mir.source_info(exit).span)
        {
            return None;
        }
        self.chain_tail(local, failed, &[end, exit])?;
        let (test, yes) = jump.arm()?;
        let Cue::ExitBranch {
            branch,
            written,
            condition,
            ..
        } = jump.cue()?
        else {
            return None;
        };
        if !matches!(condition.as_ref(),Cue::Comparison { written:Some(expr), value:true, slice:None, .. } if expr==written)
        {
            return None;
        }
        self.check_exit_branch((test, yes), *branch, written, exit)?;
        let TerminatorKind::SwitchInt { targets, .. } = self.term(test)? else {
            return None;
        };
        let no = targets.target_for_value(0).start_location();
        if no == yes
            || !self.real_edge(test, no)
            || !self.setup_dominates(moved, test)
            || !self.setup_dominates(moved, exit)
            || !self.setup_dominates(test, end)
            || !recheck::must_visit(self.mir, moved.block, test.block)
            || !recheck::must_visit(self.mir, no.block, end.block)
            || !matches!(self.single_cue(test,no)?, Cue::Comparison{
                written:Some(ref expr),value:false,slice:None,..} if expr==written)
        {
            return None;
        }
        Some((written.clone(), test, no, exit))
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
        let mut named = BTreeMap::<_, Vec<_>>::new();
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
                Fact::StorageEnd {
                    place,
                    parameter: false,
                    initialized: Some(true),
                } if place.id.projection.is_empty()
                    && matches!(p.cue(), Some(Cue::Evaluated { .. })) =>
                {
                    named.entry(place.id.local).or_default().push((i, at));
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
            let Some(&[(j, moved)]) = moves.get(&local).map(Vec::as_slice) else {
                continue;
            };
            let generic = ends.get(&local);
            let Some(&[(k, end)]) = generic.or_else(|| named.get(&local)).map(Vec::as_slice) else {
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
            let mut proof=format!("; binding {bind:?}, later tests failing via {rejected:?} drop at {drop:?}, body move at {moved:?}, storage ends {end:?}");
            if generic.is_none() {
                if c.named_chain_end(
                    local,
                    (&out[i], drop),
                    (&out[j], moved),
                    (&out[k], end),
                    &rejected,
                )
                .is_none()
                {
                    continue;
                }
                // Keep the existing specific success headings at both the move and the end.
                out[i].execution.chain_step = Some(ChainStep::WithNamedEnd(end));
                out[i].evidence.push_str(&proof);
                continue;
            }
            let mut last = ChainStep::LeftAfterMove(line);
            if let Some((written, test, no, exit)) =
                c.split_chain_end(local, drop, moved, (&out[k], end), out)
            {
                proof.push_str(&format!(
                    "; after move, {test:?} -> {no:?} reaches {end:?}, true breaks"
                ));
                last = ChainStep::LeftOnFalse(line, Box::new((written, exit)));
            }
            for (id, step) in [(i, ChainStep::Failed), (j, ChainStep::Moved), (k, last)] {
                let p = &mut out[id];
                if templates::prefix(p).is_none_or(|s| s == "On this path, ") {
                    p.execution.chain_step = Some(step);
                    p.evidence.push_str(&proof);
                }
            }
        }
    }
}
