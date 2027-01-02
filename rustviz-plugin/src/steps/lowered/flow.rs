//! Check the complete CFG before expanding ordinary continuations.
//! A node reached from two arms is charged once here and visited once
//! on each incoming word below. Block numbers need not be in order.
mod cases;
pub(super) mod conditions;
use super::*;
use crate::steps::paths::{Choice, Path, MAX_WAYS};
use mir::{BasicBlock, SwitchTargets, UnwindAction};

#[cfg(test)]
pub(super) fn blocks(b: &Body<'_>) -> Check<(Vec<usize>, BTreeSet<usize>)> {
    ordered(b, None)
}

// Ranks increase on every edge except a certified return to the test.
// Include unwind edges. Check cleanup assignments against the successful
// installation of the same value.
pub(super) fn ordered(
    b: &Body<'_>,
    cycle: Option<&iteration::Program>,
) -> Check<(Vec<usize>, BTreeSet<usize>)> {
    let order = b.basic_blocks.reverse_postorder();
    if order.len() != b.basic_blocks.len() {
        return Err((Detached, b.span));
    }
    let mut seen = BTreeSet::new();
    let mut twins = BTreeSet::new();
    let mut normal = vec![];
    let mut cleanup = BTreeSet::new();
    for &bb in order {
        let block = &b[bb];
        let term = block.terminator();
        let at = term.source_info.span;
        let cold = block.is_cleanup;
        if !seen.insert(bb)
            || term.successors().any(|next| {
                seen.contains(&next)
                    && cycle.and_then(|p| p.edge(bb, next)) != Some(crate::steps::loops::Leg::Back)
            })
        {
            return Err((Cycle, at));
        }
        if cold {
            if bb == mir::START_BLOCK {
                return Err((Cleanup, at));
            }
            cleanup.insert(bb.index());
            for (i, s) in block.statements.iter().enumerate() {
                if matches!(s.kind, S::Assign(_)) && (i != 0 || !twins.remove(&bb)) {
                    return Err((Cleanup, s.source_info.span));
                }
            }
        } else {
            normal.push(bb.index());
        }
        if let Some(UnwindAction::Cleanup(edge)) = term.unwind() {
            if cold || !b[*edge].is_cleanup {
                return Err((Cleanup, at));
            }
        }
        let next = match &term.kind {
            T::SwitchInt { discr, targets } if !cold => {
                let (Operand::Move(p) | Operand::Copy(p)) = discr else {
                    return Err((Branch, at));
                };
                // A copy can read through a named pointer. The
                // switch reader must also find its identical mention.
                match discr {
                    Operand::Copy(_) => {
                        place_type(b, *p, false).ok_or((Projection, at))?;
                    }
                    _ => place(*p, at)?,
                }
                if targets.all_targets().iter().any(|&bb| b[bb].is_cleanup) {
                    return Err((Branch, at));
                }
                continue;
            }
            T::FalseEdge {
                real_target,
                imaginary_target,
            } if !cold && !b[*imaginary_target].is_cleanup => real_target,
            T::Unreachable if !cold => continue,
            T::FalseUnwind { real_target, .. }
                if !cold && cycle.is_some_and(|p| p.control() == bb) =>
            {
                real_target
            }
            T::Goto { target } => target,
            T::Assert {
                expected: false,
                target,
                ..
            } if !cold => target,
            T::Call {
                target: Some(target),
                call_source: mir::CallSource::Normal,
                ..
            } if !cold => target,
            T::Call { .. } => return Err((Call, at)),
            T::Return if !cold => continue,
            T::UnwindResume | T::UnwindTerminate(_) if cold => continue,
            T::Drop {
                place: p,
                target,
                unwind,
                drop: None,
                async_fut: None,
                replace,
                ..
            } => {
                place_type(b, *p, true).ok_or((Projection, at))?;
                if !p.projection.is_empty() && !*replace {
                    return Err((Projection, at));
                }
                if *replace {
                    let UnwindAction::Cleanup(other) = unwind else {
                        return Err((Cleanup, at));
                    };
                    if cold || !twins.insert(*other) || !aggregate::twin(b, *target, *other, *p, at)
                    {
                        return Err((Cleanup, at));
                    }
                }
                target
            }
            _ => return Err((Branch, at)),
        };
        if b[*next].is_cleanup != cold {
            return Err((Cleanup, at));
        }
    }
    if !twins.is_empty() {
        return Err((Cleanup, b.span));
    }
    Ok((normal, cleanup))
}

/// An arm is a case of the checked switch, or its remaining values.
/// Reuse this correspondence when following the *new* runtime targets.
pub(in crate::steps) struct Switch {
    pub test: Site,
    /// First common ordinary block on all continuations.
    pub join: BasicBlock,
    cases: Vec<Option<u128>>,
    pub matching: Option<cases::Match>,
}

impl Switch {
    /// On an ordinary Boolean test, which value of the compiler
    /// operand leads into the first written arm?
    pub fn then_value(&self) -> Option<bool> {
        match self.cases.as_slice() {
            [None, Some(0)] => Some(true),
            [Some(0), None] => Some(false),
            _ => None,
        }
    }

    /// Two written arms can have one simplified target. Preserve
    /// the actual entry of the switch table for the original gotos.
    pub fn ordinal(&self, targets: &SwitchTargets, edge: Choice) -> Option<usize> {
        if edge.test != self.test || edge.arity != self.cases.len() {
            return None;
        }
        match self.cases.get(edge.arm)? {
            None => targets.all_targets().len().checked_sub(1),
            Some(v) => targets.iter().position(|(k, _)| k == *v),
        }
    }

    pub fn target(&self, targets: &SwitchTargets, edge: Choice) -> Option<BasicBlock> {
        targets
            .all_targets()
            .get(self.ordinal(targets, edge)?)
            .copied()
    }

    fn edges(&self) -> impl DoubleEndedIterator<Item = Choice> + '_ {
        (0..self.cases.len()).map(|arm| Choice {
            test: self.test,
            arity: self.cases.len(),
            arm,
        })
    }
}

pub(super) struct Routes {
    pub controls: BTreeSet<mir::Location>,
    pub paths: Paths<Vec<usize>>,
    pub switches: BTreeMap<BasicBlock, Switch>,
}

pub(super) fn walks<'tcx>(
    tcx: TyCtxt<'tcx>,
    file: &File,
    b: &Body<'tcx>,
    (normal, counts): (&[usize], &[usize]),
    size: &mut Size,
    mut prefixes: BTreeMap<rustc_span::BytePos, conditions::Prefix>,
    cycle: Option<&iteration::Program>,
) -> Check<Routes> {
    // Count suffixes per *edge*. In particular, a repeated successor
    // cannot erase the second choice. Do no unfolding above the bound.
    let header = cycle.map(|p| p.header());
    let mut switches = BTreeMap::new();
    let mut markers = cases::Markers::default();
    let mut suffix = vec![0usize; b.basic_blocks.len()];
    let mut next = vec![None; b.basic_blocks.len()];
    for &n in normal.iter().rev() {
        let bb = BasicBlock::from_usize(n);
        let term = b[bb].terminator();
        let at = term.source_info.span;
        let continuations = |q: BasicBlock| {
            if Some(q) == header {
                1
            } else {
                suffix[q.index()]
            }
        };
        suffix[n] = match &term.kind {
            T::Return => 1,
            T::Unreachable => {
                markers.pending.insert(bb);
                0
            }
            T::FalseEdge { real_target, .. } => {
                markers.pending.insert(bb);
                next[n] = Some(*real_target);
                continuations(*real_target)
            }
            T::SwitchInt { targets, .. } => {
                let mut switch = if let Some(it) = cycle
                    .and_then(|p| p.items.as_ref())
                    .filter(|it| it.dispatch.block == bb)
                {
                    // The compiler builds None first. The body is
                    // always arm zero in the common visit graph.
                    if !markers.pending.remove(&it.empty) || !markers.pending.remove(&it.impossible)
                    {
                        return Err((Branch, at));
                    }
                    Switch {
                        test: file.original_site(at).ok_or((Branch, at))?,
                        join: mir::START_BLOCK,
                        cases: vec![Some(1), Some(0)],
                        matching: None,
                    }
                } else {
                    markers.switch(tcx, file, b, bb, counts)?
                };
                if let Some(prefix) = prefixes.remove(&at.lo()) {
                    prefix.apply(file, at, &mut switch)?;
                }
                let mut ways = 0usize;
                for c in switch.edges() {
                    let target = switch.target(targets, c).ok_or((Branch, at))?;
                    ways = ways.saturating_add(continuations(target));
                }
                switches.insert(bb, switch);
                ways
            }
            _ => {
                let mut successors = term.successors().filter(|&target| !b[target].is_cleanup);
                let target = successors.next().ok_or((Branch, at))?;
                if successors.next().is_some() {
                    return Err((Branch, at));
                }
                next[n] = Some(target);
                continuations(target)
            }
        };
    }
    let starts = std::iter::once(mir::START_BLOCK).chain(header);
    let ways = starts
        .clone()
        .fold(0usize, |sum, bb| sum.saturating_add(suffix[bb.index()]));
    if ways == 0 || !markers.pending.is_empty() || !prefixes.is_empty() {
        return Err((Branch, b.span));
    }
    let mut controls = markers.statements;
    if let Some(cycle) = cycle {
        if let Some((loc, _)) = cycle.storage {
            controls.insert(loc);
        }
        if let Some(it) = &cycle.items {
            if !controls.is_disjoint(&it.controls) {
                return Err((Branch, b.span));
            }
            controls.extend(&it.controls);
        }
        for (block, row) in b.basic_blocks.iter_enumerated() {
            // For a pattern test a jump to the header can inherit
            // the desugaring span. Both the header and each incoming
            // goto have already been checked against this exact loop.
            let term = row.terminator();
            if cycle.items.is_none() && cycle.generated(term.source_info.span) {
                match term.kind {
                    T::FalseUnwind { .. } if block == cycle.control() => (),
                    T::Goto { target } if target == cycle.header() => (),
                    _ => return Err((Branch, term.source_info.span)),
                }
                controls.insert(b.terminator_loc(block));
            }
            for (statement_index, s) in row.statements.iter().enumerate() {
                let loc = mir::Location {
                    block,
                    statement_index,
                };
                if (cycle.items.is_none() && cycle.generated(s.source_info.span))
                    || cycle.jumps.contains_key(&loc)
                {
                    controls.insert(loc);
                }
            }
        }
    }
    // Each static tree is read once here. The visit bound is
    // checked again as distinct arrivals are discovered.
    size.ways = ways;
    if ways > MAX_WAYS {
        return Err((
            Budget {
                ways,
                dimension: "ways",
                measured: ways,
                limit: MAX_WAYS,
            },
            b.span,
        ));
    }
    if switches.is_empty() && cycle.is_none() {
        return Ok(Routes {
            controls,
            paths: Paths::straight(normal.to_vec()),
            switches,
        });
    }
    if let Some((dimension, measured, limit)) = size.excess() {
        return Err((
            Budget {
                ways,
                dimension,
                measured,
                limit,
            },
            b.span,
        ));
    }
    // Intersect the already computed chains of postdominators.
    // Topological ranks increase strictly down each chain.
    let mut rank = vec![0; next.len()];
    for (i, &n) in normal.iter().enumerate() {
        rank[n] = i;
    }
    let mut post = next.clone();
    // A shared suffix of two breaks is outside the abandoned
    // choice. Intersect only paths which have not left that choice.
    let mut departures = BTreeSet::new();
    if let Some(p) = cycle.filter(|p| p.syntax.has_jumps()) {
        departures.extend(p.jumps.keys().map(|l| l.block));
        departures.extend(p.continues.keys().map(|(l, _)| l.block));
        departures.insert(p.control());
        for at in &departures {
            post[at.index()] = None;
        }
    }
    for &n in normal.iter().rev() {
        let bb = BasicBlock::from_usize(n);
        let Some(switch) = switches.get_mut(&bb) else {
            continue;
        };
        if let Some(p) = cycle.filter(|p| Some(switch.test) == p.syntax.test) {
            // A loop closes on one of two edges, never at a shared
            // successor of its arms.
            switch.join = p.header();
            post[n] = None;
            continue;
        }
        // Either or both scalar entries can themselves cross a
        // jump before the first instruction of their shared target.
        if cycle.is_some_and(|p| p.continues.keys().any(|(l, _)| *l == b.terminator_loc(bb))) {
            switch.join = bb;
            post[n] = None;
            continue;
        }
        let term = b[bb].terminator();
        let T::SwitchInt { targets, .. } = &term.kind else {
            return Err((Branch, b.span));
        };
        let bad = (Branch, term.source_info.span);
        let mut arms = switch.edges().map(|c| switch.target(targets, c).ok_or(bad));
        let mut join = arms.next().ok_or(bad)??;
        'arms: for edge in arms {
            let mut other = edge?;
            while join != other {
                let first = if rank[join.index()] < rank[other.index()] {
                    &mut join
                } else {
                    &mut other
                };
                let Some(succ) = post[first.index()] else {
                    if departures.is_empty() {
                        return Err(bad);
                    }
                    // No common continuing block. The path reader
                    // must witness either the construction join
                    // or a transfer, even within a merged block.
                    join = bb;
                    break 'arms;
                };
                *first = succ;
            }
        }
        switch.join = join;
        post[n] = (join != bb && !departures.contains(&bb)).then_some(join);
    }

    let mut paths = Vec::with_capacity(ways);
    let mut trees = vec![];
    for root in starts {
        let mut exits = vec![];
        let mut work = vec![(root, vec![], vec![])];
        while let Some((mut bb, via, mut value)) = work.pop() {
            loop {
                if !value.is_empty() && Some(bb) == header {
                    exits.push(Some(1));
                    paths.push(Path { via, value });
                    break;
                }
                value.push(bb.index());
                if let Some(target) = next[bb.index()] {
                    bb = target;
                    continue;
                }
                let term = b[bb].terminator();
                match &term.kind {
                    T::Return => {
                        exits.push(None);
                        paths.push(Path { via, value })
                    }
                    T::SwitchInt { targets, .. } => {
                        let switch = &switches[&bb];
                        for c in switch.edges().rev() {
                            let mut key = via.clone();
                            key.push(c);
                            let target = switch
                                .target(targets, c)
                                .ok_or((Branch, term.source_info.span))?;
                            work.push((target, key, value.clone()));
                        }
                    }
                    _ => return Err((Branch, term.source_info.span)),
                }
                break;
            }
        }
        trees.push(exits);
    }
    if paths.len() != ways {
        return Err((Branch, b.span));
    }
    let paths = Paths::from_entries(trees, paths).map_err(|()| (Branch, b.span))?;
    Ok(Routes {
        paths,
        switches,
        controls,
    })
}
