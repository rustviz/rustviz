//! Check the complete CFG before expanding ordinary continuations.
//! A node reached from two arms is charged once here and visited once
//! on each incoming word below. Block numbers need not be in order.
mod cases;
pub(super) mod conditions;
use super::*;
use crate::steps::paths::{Choice, Path, MAX_WAYS};
use mir::{BasicBlock, SwitchTargets, UnwindAction};

// Successors include the unwind edges. A topological rank for every
// edge certifies acyclicity even across a join. Check all cleanup
// assignments against the successful installation of the same value.
pub(super) fn blocks(
    b: &Body<'_>,
    assertions: &assertions::Checks,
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
        if !seen.insert(bb) || term.successors().any(|next| seen.contains(&next)) {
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
        } else if !assertions.failures.contains(&bb) {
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
            T::Goto { target } => target,
            T::Assert { target, .. } if !cold => target,
            T::Call {
                target: Some(target),
                call_source: mir::CallSource::Normal | mir::CallSource::OverloadedOperator,
                ..
            } if !cold => target,
            T::Call { target: None, .. } if !cold && assertions.failures.contains(&bb) => continue,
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

    pub fn target(&self, targets: &SwitchTargets, edge: Choice) -> Option<BasicBlock> {
        if edge.test != self.test || edge.arity != self.cases.len() {
            return None;
        }
        match self.cases.get(edge.arm)? {
            None => Some(targets.otherwise()),
            Some(v) => targets.iter().find(|(k, _)| k == v).map(|(_, b)| b),
        }
    }

    fn edges(&self) -> impl DoubleEndedIterator<Item = Choice> + '_ {
        (0..self.cases.len()).map(|arm| Choice {
            test: self.test,
            arity: self.cases.len(),
            determined: false,
            arm,
        })
    }
}

pub(super) struct Routes {
    pub gates: BTreeMap<BasicBlock, (assertions::Gate, Site)>,
    pub controls: BTreeSet<mir::Location>,
    pub paths: Paths<Vec<usize>>,
    pub switches: BTreeMap<BasicBlock, Switch>,
}

pub(super) fn walks<'tcx>(
    tcx: TyCtxt<'tcx>,
    file: &File,
    b: &Body<'tcx>,
    normal: &[usize],
    size: &mut Size,
    counts: &[usize],
    mut conditions: conditions::Conditions,
    assertions: &assertions::Checks,
) -> Check<Routes> {
    // Count suffixes per *edge*. In particular, a repeated successor
    // cannot erase the second choice. Do no unfolding above the bound.
    let mut switches = BTreeMap::new();
    let mut gates = BTreeMap::new();
    let mut markers = cases::Markers::default();
    let mut suffix = vec![0usize; b.basic_blocks.len()];
    let mut next = vec![None; b.basic_blocks.len()];
    for &n in normal.iter().rev() {
        let bb = BasicBlock::from_usize(n);
        let term = b[bb].terminator();
        let at = term.source_info.span;
        suffix[n] = match &term.kind {
            T::Return => 1,
            T::Unreachable => {
                markers.pending.insert(bb);
                0
            }
            T::FalseEdge { real_target, .. } => {
                markers.pending.insert(bb);
                next[n] = Some(*real_target);
                suffix[real_target.index()]
            }
            T::SwitchInt { .. } if assertions.tests.contains_key(&bb) => {
                let target = assertions.tests[&bb].success;
                next[n] = Some(target);
                suffix[target.index()]
            }
            T::SwitchInt { targets, .. } => {
                let mut switch = markers.switch(tcx, file, b, bb, counts)?;
                let gate = assertions.boolean.gates.get(&bb).copied();
                conditions.apply(at, &mut switch, gate)?;
                if let Some(gate) = gate {
                    gates.insert(bb, (gate, switch.test));
                    next[n] = Some(gate.success);
                    suffix[gate.success.index()]
                } else {
                    let mut ways = 0usize;
                    for c in switch.edges() {
                        let target = switch.target(targets, c).ok_or((Branch, at))?;
                        ways = ways.saturating_add(suffix[target.index()]);
                    }
                    switches.insert(bb, switch);
                    ways
                }
            }
            _ => {
                let mut successors = term.successors().filter(|&target| !b[target].is_cleanup);
                let target = successors.next().ok_or((Branch, at))?;
                if successors.next().is_some() {
                    return Err((Branch, at));
                }
                next[n] = Some(target);
                suffix[target.index()]
            }
        };
    }
    let ways = suffix[mir::START_BLOCK.index()];
    if gates.len() != assertions.boolean.gates.len()
        || ways == 0
        || !markers.pending.is_empty()
        || !conditions.complete()
    {
        return Err((Branch, b.span));
    }
    let controls = markers.statements;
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
    if switches.is_empty() {
        return Ok(Routes {
            gates,
            controls,
            paths: Paths::straight(normal.to_vec()),
            switches,
        });
    }
    if let Some((dimension, measured, limit)) = size.excess(0) {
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
    for &n in normal.iter().rev() {
        let bb = BasicBlock::from_usize(n);
        let Some(switch) = switches.get_mut(&bb) else {
            continue;
        };
        let term = b[bb].terminator();
        let T::SwitchInt { targets, .. } = &term.kind else {
            return Err((Branch, b.span));
        };
        let bad = (Branch, term.source_info.span);
        let mut arms = switch.edges().map(|c| switch.target(targets, c).ok_or(bad));
        let mut join = arms.next().ok_or(bad)??;
        for edge in arms {
            let mut other = edge?;
            while join != other {
                let first = if rank[join.index()] < rank[other.index()] {
                    &mut join
                } else {
                    &mut other
                };
                *first = post[first.index()].ok_or(bad)?;
            }
        }
        switch.join = join;
        post[n] = Some(join);
    }

    let mut paths = Vec::with_capacity(ways);
    let mut work = vec![(mir::START_BLOCK, vec![], vec![])];
    while let Some((mut bb, via, mut value)) = work.pop() {
        loop {
            value.push(bb.index());
            if let Some(target) = next[bb.index()] {
                bb = target;
                continue;
            }
            let term = b[bb].terminator();
            match &term.kind {
                T::Return => paths.push(Path { via, value }),
                T::SwitchInt { targets, .. } => {
                    let switch = &switches[&bb];
                    for c in switch.edges().rev() {
                        let mut key = via.clone();
                        conditions.follow(&mut key, c);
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
    if paths.len() != ways {
        return Err((Branch, b.span));
    }
    let paths = Paths::try_from(paths).map_err(|()| (Branch, b.span))?;
    Ok(Routes {
        gates,
        paths,
        switches,
        controls,
    })
}
