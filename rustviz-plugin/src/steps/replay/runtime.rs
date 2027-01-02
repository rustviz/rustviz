//! Which potential drops survive elaboration? Label the original
//! candidates and tests on a private copy. A test uses the same case
//! of its new target table. A flag uses its last *compiler* write.
//! Each visit to a shared drop ladder starts with its own flag state.
use super::{lowered, Check, Error};
use crate::steps::paths::Choice;
use rustc_middle::{
    mir::{
        self, BasicBlock, Body, Local, Operand, Rvalue, StatementKind as S, TerminatorKind as T,
    },
    ty::TyCtxt,
};
use std::collections::{BTreeMap, BTreeSet, VecDeque};

pub(super) struct Runtime<'tcx> {
    body: Body<'tcx>,
    // Indices in the private source-scope table to original blocks.
    labels: BTreeMap<usize, BasicBlock>,
    flags: BTreeSet<Local>,
    header: Option<BasicBlock>,
    /// SimplifyCfg can erase a switch with a single successor.
    /// Keep charging both source visits and their original labels.
    erased: BTreeSet<BasicBlock>,
}

impl<'tcx> Runtime<'tcx> {
    pub fn new(tcx: TyCtxt<'tcx>, original: &Body<'tcx>) -> Check<Self> {
        let mut body = original.clone();
        let mut labels = BTreeMap::new();
        let mut erased = BTreeSet::new();
        for (bb, block) in original.basic_blocks.iter_enumerated() {
            let term = block.terminator();
            if block.is_cleanup || !matches!(term.kind, T::Drop { .. } | T::SwitchInt { .. }) {
                continue;
            }
            if let T::SwitchInt { targets, .. } = &term.kind {
                // Removing the empty pattern candidate leaves its
                // real target and has no ordinary effect or drop.
                let real = |t: BasicBlock| match original[t].terminator().kind {
                    T::FalseEdge { real_target, .. } if original[t].statements.is_empty() => {
                        real_target
                    }
                    _ => t,
                };
                if targets
                    .all_targets()
                    .iter()
                    .all(|&t| real(t) == real(targets.otherwise()))
                {
                    erased.insert(bb);
                }
            }
            let parent = term.source_info.scope;
            let mut scope = body.source_scopes[parent].clone();
            scope.parent_scope = Some(parent);
            let label = body.source_scopes.push(scope);
            body.basic_blocks.as_mut_preserves_cfg()[bb]
                .terminator_mut()
                .source_info
                .scope = label;
            labels.insert(label.index(), bb);
        }
        rustc_mir_transform::run_analysis_to_runtime_passes(tcx, &mut body);
        let mut flags = BTreeSet::new();
        for block in body.basic_blocks.iter().filter(|bb| !bb.is_cleanup) {
            let term = block.terminator();
            let T::SwitchInt { discr, targets } = &term.kind else {
                continue;
            };
            let label = term.source_info.scope;
            let source = labels.get(&label.index()).ok_or(Error::RuntimePath)?;
            match &original[*source].terminator().kind {
                T::SwitchInt {
                    discr: input,
                    targets: cases,
                } => {
                    erased.remove(source);
                    if discr != input || cases.all_values() != targets.all_values() {
                        return Err(Error::RuntimePath);
                    }
                }
                T::Drop { .. } => {
                    let Operand::Copy(p) = discr else {
                        return Err(Error::RuntimeDrop);
                    };
                    let Some((0, _, yes)) = targets.as_static_if() else {
                        return Err(Error::RuntimeDrop);
                    };
                    let kept = body[yes].terminator();
                    if !p.projection.is_empty()
                        || p.local.index() < original.local_decls.len()
                        || !body.local_decls[p.local].ty.is_bool()
                        || kept.source_info.scope != label
                        || !matches!(kept.kind, T::Drop { .. })
                    {
                        return Err(Error::RuntimeDrop);
                    }
                    flags.insert(p.local);
                }
                _ => return Err(Error::RuntimePath),
            }
        }
        // The cleanup pass can fold an empty header into its real
        // successor. Locate the destination of all returning edges
        // in the elaborated graph itself. The input has one loop.
        let mut seen = BTreeSet::new();
        let mut header = None;
        for &bb in body.basic_blocks.reverse_postorder() {
            if body[bb].is_cleanup {
                continue;
            }
            seen.insert(bb);
            for target in body[bb].terminator().successors() {
                if seen.contains(&target) && *header.get_or_insert(target) != target {
                    return Err(Error::RuntimePath);
                }
            }
        }
        Ok(Self {
            body,
            header,
            erased,
            labels,
            flags,
        })
    }

    pub fn drops(
        &self,
        original: &Body<'tcx>,
        program: &lowered::Program,
        via: &[Choice],
        mut arrivals: usize,
    ) -> Check<VecDeque<BasicBlock>> {
        if program.iteration.as_ref().is_some_and(|p| p.repeats()) != self.header.is_some() {
            return Err(Error::RuntimePath);
        }
        // No back edge remains when all body alternatives break.
        // Elaboration can even erase the header. The first labelled
        // decision or potential drop of the second piece must not
        // consume a choice or pay a drop in the incoming piece.
        let mut stop_at = None;
        if program.iteration.is_some() && self.header.is_none() {
            if arrivals == 0 {
                let (next, _) = program.normal.entries().nth(1).ok_or(Error::RuntimePath)?;
                stop_at = Some(
                    next.iter()
                        .flat_map(|p| p.value.iter().copied())
                        .collect::<BTreeSet<_>>(),
                );
            } else if arrivals == 1 {
                arrivals = 0;
            } else {
                return Err(Error::RuntimePath);
            }
        }
        let retained: Vec<_> = via
            .iter()
            .filter(|c| {
                !self
                    .erased
                    .iter()
                    .any(|at| program.switches.get(at).is_some_and(|s| s.test == c.test))
            })
            .copied()
            .collect();
        let mut choices = retained.iter();
        let mut flags = BTreeMap::new();
        let mut bb = mir::START_BLOCK;
        let mut seen = BTreeSet::new();
        let mut spent = BTreeSet::new();
        let mut kept = VecDeque::new();
        loop {
            if self.header == Some(bb) {
                if arrivals == 0 {
                    if choices.next().is_some() {
                        return Err(Error::RuntimePath);
                    }
                    return Ok(kept);
                }
                arrivals -= 1;
            }
            let block = &self.body[bb];
            if block.is_cleanup || !seen.insert((bb, choices.len(), arrivals)) {
                return Err(Error::RuntimePath);
            }
            for s in &block.statements {
                if let S::Assign(pair) = &s.kind {
                    let dst = pair.0;
                    if self.flags.contains(&dst.local) {
                        let Rvalue::Use(Operand::Constant(c)) = &pair.1 else {
                            return Err(Error::RuntimeDrop);
                        };
                        if !dst.projection.is_empty() {
                            return Err(Error::RuntimeDrop);
                        }
                        flags.insert(dst.local, c.const_.try_to_bool().ok_or(Error::RuntimeDrop)?);
                    }
                }
            }
            let term = block.terminator();
            let label = || self.labels.get(&term.source_info.scope.index()).copied();
            if stop_at
                .as_ref()
                .is_some_and(|next| label().is_some_and(|k| next.contains(&k.index())))
            {
                if choices.next().is_some() {
                    return Err(Error::RuntimePath);
                }
                return Ok(kept);
            }
            bb = match &term.kind {
                T::Goto { target }
                | T::Assert { target, .. }
                | T::Call {
                    target: Some(target),
                    ..
                } => *target,
                T::Drop { place, target, .. } => {
                    let source = label().ok_or(Error::RuntimeDrop)?;
                    if !spent.insert((source, choices.len(), arrivals))
                        || !matches!(&original[source].terminator().kind, T::Drop { place: expected, .. } if place == expected)
                    {
                        return Err(Error::RuntimeDrop);
                    }
                    kept.push_back(source);
                    *target
                }
                T::SwitchInt { discr, targets } => {
                    let source = label().ok_or(Error::RuntimePath)?;
                    if let Some(switch) = program.switches.get(&source) {
                        let edge = *choices.next().ok_or(Error::RuntimePath)?;
                        switch.target(targets, edge).ok_or(Error::RuntimePath)?
                    } else {
                        let Operand::Copy(p) = discr else {
                            return Err(Error::RuntimeDrop);
                        };
                        let set = *flags.get(&p.local).ok_or(Error::RuntimeDrop)?;
                        targets.target_for_value(u128::from(set))
                    }
                }
                T::Return if arrivals == 0 && choices.next().is_none() => return Ok(kept),
                _ => return Err(Error::RuntimePath),
            }
        }
    }
}
