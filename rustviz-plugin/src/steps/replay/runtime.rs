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

/// One normal trail for each possible private tag. None is one
/// whole Drop. Some([]) is the empty trail. Field paths in a
/// nonempty trail identify the actual retained instructions.
pub(in crate::steps) type Table = Vec<Option<Vec<Vec<usize>>>>;
type Flags = BTreeMap<Local, bool>;

/// One earlier terminator may turn into several projected drops.
/// Preserve their order and check it against the live children.
#[derive(Debug, PartialEq, Eq)]
pub(super) struct Group {
    pub candidate: BasicBlock,
    pub cases: Table,
    pub fields: Option<Vec<Vec<usize>>>,
}

pub(super) struct Runtime<'tcx> {
    body: Body<'tcx>,
    // Indices in the private source-scope table to original blocks.
    labels: BTreeMap<usize, BasicBlock>,
    tests: BTreeSet<BasicBlock>,
    flags: BTreeSet<Local>,
    ladders: BTreeMap<BasicBlock, Vec<BasicBlock>>,
    folded: BTreeMap<BasicBlock, Vec<(BasicBlock, usize)>>,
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
        let mut tests = BTreeSet::new();
        let mut parts = BTreeMap::new();
        let mut ladders = BTreeMap::new();
        let mut folded = BTreeMap::<BasicBlock, Vec<(BasicBlock, usize)>>::new();
        let mut tags = BTreeSet::new();
        for (bb, block) in body
            .basic_blocks
            .iter_enumerated()
            .filter(|(_, bb)| !bb.is_cleanup)
        {
            let term = block.terminator();
            // SimplifyCfg can join a private test to the preceding
            // code. If every target coincides it removes the switch,
            // leaving the labelled discriminant at its exact position.
            for (i, s) in block.statements.iter().enumerate() {
                let S::Assign(pair) = &s.kind else { continue };
                let Rvalue::Discriminant(place) = pair.1 else {
                    continue;
                };
                let dest = pair.0;
                if dest.local.index() < original.local_decls.len() {
                    continue;
                }
                let scope = s.source_info.scope;
                let &candidate = labels.get(&scope.index()).ok_or(Error::RuntimeDrop)?;
                if !matches!(original[candidate].terminator().kind,T::Drop{place:q,..} if q==place)
                    || !place.projection.is_empty()
                    || !dest.projection.is_empty()
                    || !tags.insert(candidate)
                {
                    return Err(Error::Elaboration("private discriminant"));
                }
                let d = original.local_decls[place.local]
                    .ty
                    .ty_adt_def()
                    .filter(|d| d.is_enum() && !d.variants().is_empty())
                    .ok_or(Error::RuntimeDrop)?;
                if matches!(term.kind,T::SwitchInt{discr:Operand::Move(p),..} if p==dest) {
                    if term.source_info.scope != scope || i + 1 != block.statements.len() {
                        return Err(Error::RuntimeDrop);
                    }
                } else {
                    folded
                        .entry(bb)
                        .or_default()
                        .push((candidate, d.variants().len()));
                }
            }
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
                        // Check the projection against the very same root
                        // as the original Drop, including a private subject.
                        lowered::component(tcx, original, place).ok_or(Error::RuntimeDrop)?;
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
                    if discr != input
                        || cases.all_values() != targets.all_values()
                        || !tests.insert(*source)
                    {
                        return Err(Error::RuntimePath);
                    }
                }
                T::Drop { place, .. } if matches!(discr, Operand::Move(_)) => {
                    if !tags.contains(source)
                        || folded
                            .get(&bb)
                            .is_some_and(|xs| xs.iter().any(|(b, _)| b == source))
                    {
                        return Err(Error::Elaboration("dispatch without a test"));
                    }
                    let d = original.local_decls[place.local]
                        .ty
                        .ty_adt_def()
                        .filter(|d| d.is_enum())
                        .ok_or(Error::RuntimeDrop)?;
                    let keys = d.discriminants(tcx).map(|(_, v)| v.val).collect::<Vec<_>>();
                    let mut remaining = targets.iter().map(|(v, _)| v).collect::<BTreeSet<_>>();
                    if remaining.len() != targets.all_values().len() || keys.is_empty() {
                        return Err(Error::RuntimeDrop);
                    }
                    let mut edges = vec![];
                    for k in keys {
                        remaining.remove(&k);
                        edges.push(targets.target_for_value(k));
                    }
                    if !remaining.is_empty() {
                        return Err(Error::RuntimeDrop);
                    }
                    ladders.insert(bb, edges);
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
                        || !(kept.source_info.scope==label&&matches!(kept.kind,T::Drop{..}
                           | T::SwitchInt{discr:Operand::Move(_),..})
                           || body[yes].statements.iter().any(|s|s.source_info.scope==label && matches!(&s.kind,S::Assign(a) if matches!(a.1,Rvalue::Discriminant(_)))))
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
        if !parts.is_empty() || !tags.is_empty() {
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
            tests,
            flags,
            ladders,
            folded,
        })
    }

    fn writes(&self, bb: BasicBlock, flags: &mut Flags) -> Check<()> {
        let block = &self.body[bb];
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

        Ok(())
    }

    // Follow even an empty route. No original choice, call or
    // instruction of another candidate can be spent inside one.
    // Flag writes may differ. A later test needs another common
    // write if these paths do not leave its value determined.
    fn dispatch(&self, bb: BasicBlock, flags: &mut Flags) -> Check<(BasicBlock, Table)> {
        let scope = self.body[bb].terminator().source_info.scope;
        let mut result = vec![];
        let mut join = None;
        let mut common: Option<Flags> = None;
        for &start in &self.ladders[&bb] {
            let mut local = flags.clone();
            let mut at = start;
            let mut visited = BTreeSet::new();
            let mut bill = Some(vec![]);
            loop {
                let block = &self.body[at];
                if block.is_cleanup || !visited.insert(at) {
                    return Err(Error::RuntimePath);
                }
                let term = block.terminator();
                if term.source_info.scope != scope {
                    if *join.get_or_insert(at) != at {
                        return Err(Error::Elaboration("split continuation"));
                    }
                    break;
                }
                self.writes(at, &mut local)?;
                at = match &term.kind {
                    T::Goto { target } => *target,
                    T::SwitchInt {
                        discr: Operand::Copy(p),
                        targets,
                    } => {
                        let flag = local
                            .get(&p.local)
                            .ok_or(Error::Elaboration("missing field flag"))?;
                        targets.target_for_value(u128::from(*flag))
                    }
                    T::Drop { target, .. } => {
                        let paid = bill.as_mut().ok_or(Error::RuntimeDrop)?;
                        if let Some(path) = self.parts.get(&at) {
                            paid.push(path.clone());
                        } else if paid.is_empty() {
                            bill = None
                        } else {
                            return Err(Error::RuntimeDrop);
                        }
                        *target
                    }
                    _ => return Err(Error::Elaboration("foreign instruction")),
                };
            }
            if let Some(known) = &mut common {
                known.retain(|k, v| local.get(k) == Some(v))
            } else {
                common = Some(local)
            }
            result.push(bill);
        }
        *flags = common.ok_or(Error::RuntimeDrop)?;
        Ok((join.ok_or(Error::RuntimeDrop)?, result))
    }

    pub fn drops(
        &self,
        original: &Body<'tcx>,
        program: &lowered::Program,
        via: &[Choice],
    ) -> Check<VecDeque<Group>> {
        let mut choices = via.iter();
        let mut pending: Option<(BasicBlock, Choice, usize)> = None;
        let mut flags = BTreeMap::new();
        let mut bb = mir::START_BLOCK;
        let mut seen = BTreeSet::new();
        let mut spent = BTreeSet::new();
        let mut kept = VecDeque::<Group>::new();
        let mut folded = BTreeMap::new();
        loop {
            let block = &self.body[bb];
            if block.is_cleanup || !seen.insert(bb) {
                return Err(Error::RuntimePath);
            }
            if pending.is_some() && !matches!(block.terminator().kind, T::SwitchInt { .. }) {
                return Err(Error::RuntimePath);
            }
            self.writes(bb, &mut flags)?;
            for &(candidate, width) in self.folded.get(&bb).into_iter().flatten() {
                if !spent.insert(candidate) {
                    return Err(Error::RuntimeDrop);
                }
                folded.insert(candidate, width);
                kept.push_back(Group {
                    candidate,
                    fields: Some(vec![]),
                    cases: vec![],
                });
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
                                cases: vec![],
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
                            cases: vec![],
                            fields: None,
                        });
                    }
                    *target
                }
                T::SwitchInt { discr, targets } => {
                    let source = label().ok_or(Error::RuntimePath)?;
                    if let Some((series, choice, index)) = pending.take() {
                        let switch = program.switches.get(&series).ok_or(Error::RuntimePath)?;
                        let checks = switch
                            .series
                            .as_ref()
                            .and_then(|s| s.runtime_tail(choice, original, &self.tests))
                            .ok_or(Error::RuntimePath)?;
                        let step = checks.get(index).ok_or(Error::RuntimePath)?;
                        if step.block != source {
                            return Err(Error::RuntimePath);
                        }
                        if index + 1 < checks.len() {
                            pending = Some((series, choice, index + 1));
                        }
                        step.next(targets).ok_or(Error::RuntimePath)?
                    } else if let Some(switch) = program.switches.get(&source) {
                        let edge = *choices.next().ok_or(Error::RuntimePath)?;
                        if let Some(series) = &switch.series {
                            if !series
                                .runtime_tail(edge, original, &self.tests)
                                .ok_or(Error::RuntimePath)?
                                .is_empty()
                            {
                                pending = Some((source, edge, 0usize));
                            }
                        }
                        switch.target(targets, edge).ok_or(Error::RuntimePath)?
                    } else if self.ladders.contains_key(&bb) {
                        if !spent.insert(source) {
                            return Err(Error::RuntimeDrop);
                        }
                        let (next, cases) = self.dispatch(bb, &mut flags)?;
                        kept.push_back(Group {
                            candidate: source,
                            fields: None,
                            cases,
                        });
                        next
                    } else {
                        let Operand::Copy(p) = discr else {
                            return Err(Error::RuntimeDrop);
                        };
                        let set = *flags.get(&p.local).ok_or(Error::RuntimeDrop)?;
                        targets.target_for_value(u128::from(set))
                    }
                }
                T::Return if pending.is_none() && choices.next().is_none() => {
                    for g in &mut kept {
                        if let Some(n) = folded.remove(&g.candidate) {
                            let fields = g.fields.take().ok_or(Error::RuntimeDrop)?;
                            if n > 1 && !fields.is_empty() {
                                return Err(Error::Elaboration(
                                    "shared projection on different variants",
                                ));
                            }
                            g.cases = vec![Some(fields); n]
                        }
                    }
                    if !folded.is_empty() {
                        return Err(Error::RuntimeDrop);
                    }
                    return Ok(kept);
                }
                _ => return Err(Error::RuntimePath),
            }
        }
    }
}
