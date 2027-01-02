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

/// One earlier terminator may turn into several projected drops.
/// Preserve their order and check it against the live children.
#[derive(Debug, PartialEq, Eq)]
pub(super) struct Group {
    pub candidate: BasicBlock,
    pub fields: Option<Vec<Vec<usize>>>,
}

pub(super) struct Runtime<'tcx> {
    body: Body<'tcx>,
    // Indices in the private source-scope table to original blocks.
    labels: BTreeMap<usize, BasicBlock>,
    flags: BTreeSet<Local>,
    parts: BTreeMap<BasicBlock, Vec<usize>>,
}

impl<'tcx> Runtime<'tcx> {
    pub fn new(tcx: TyCtxt<'tcx>, original: &Body<'tcx>) -> Check<Self> {
        let mut body = original.clone();
        let mut labels = BTreeMap::new();
        for (bb, block) in original.basic_blocks.iter_enumerated() {
            let term = block.terminator();
            if block.is_cleanup || !matches!(term.kind, T::Drop { .. } | T::SwitchInt { .. }) {
                continue;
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
        let mut parts = BTreeMap::new();
        for (bb, block) in body
            .basic_blocks
            .iter_enumerated()
            .filter(|(_, bb)| !bb.is_cleanup)
        {
            let term = block.terminator();
            if let T::Drop { place, .. } = term.kind {
                let &source = labels
                    .get(&term.source_info.scope.index())
                    .ok_or(Error::RuntimeDrop)?;
                let T::Drop {
                    place: expected, ..
                } = original[source].terminator().kind
                else {
                    return Err(Error::RuntimeDrop);
                };
                if place != expected {
                    let (path, _, _) =
                        lowered::member(tcx, original, place).ok_or(Error::RuntimeDrop)?;
                    if expected.local != place.local
                        || !place
                            .projection
                            .as_ref()
                            .starts_with(expected.projection.as_ref())
                    {
                        return Err(Error::RuntimeDrop);
                    }
                    parts.insert(bb, path);
                }
            }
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
        // Erasing the private labels after an expansion must leave
        // exactly the ordinary elaboration, including cleanup edges.
        if !parts.is_empty() {
            let mut plain = original.clone();
            rustc_mir_transform::run_analysis_to_runtime_passes(tcx, &mut plain);
            if plain.basic_blocks.len() != body.basic_blocks.len()
                || plain
                    .local_decls
                    .iter()
                    .map(|d| d.ty)
                    .ne(body.local_decls.iter().map(|d| d.ty))
                || plain
                    .basic_blocks
                    .iter()
                    .zip(body.basic_blocks.iter())
                    .any(|(a, b)| {
                        a.is_cleanup != b.is_cleanup
                            || a.terminator().kind != b.terminator().kind
                            || a.statements
                                .iter()
                                .map(|s| &s.kind)
                                .ne(b.statements.iter().map(|s| &s.kind))
                    })
            {
                return Err(Error::RuntimeDrop);
            }
        }
        Ok(Self {
            body,
            parts,
            labels,
            flags,
        })
    }

    pub fn drops(
        &self,
        original: &Body<'tcx>,
        program: &lowered::Program,
        via: &[Choice],
    ) -> Check<VecDeque<Group>> {
        let mut choices = via.iter();
        let mut flags = BTreeMap::new();
        let mut bb = mir::START_BLOCK;
        let mut seen = BTreeSet::new();
        let mut spent = BTreeSet::new();
        let mut kept = VecDeque::<Group>::new();
        loop {
            let block = &self.body[bb];
            if block.is_cleanup || !seen.insert(bb) {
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
            bb = match &term.kind {
                T::Goto { target }
                | T::Assert { target, .. }
                | T::Call {
                    target: Some(target),
                    ..
                } => *target,
                T::Drop { place, target, .. } => {
                    let source = label().ok_or(Error::RuntimeDrop)?;
                    if let Some(path) = self.parts.get(&bb) {
                        if spent.insert(source) {
                            kept.push_back(Group {
                                candidate: source,
                                fields: Some(vec![]),
                            });
                        }
                        kept.back_mut()
                            .filter(|g| g.candidate == source)
                            .and_then(|g| g.fields.as_mut())
                            .ok_or(Error::RuntimeDrop)?
                            .push(path.clone());
                    } else {
                        if !spent.insert(source)
                            || !matches!(&original[source].terminator().kind, T::Drop {place:expected,..} if place==expected)
                        {
                            return Err(Error::RuntimeDrop);
                        }
                        kept.push_back(Group {
                            candidate: source,
                            fields: None,
                        });
                    }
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
                T::Return if choices.next().is_none() => return Ok(kept),
                _ => return Err(Error::RuntimePath),
            }
        }
    }
}
