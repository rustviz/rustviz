//! The last field need not be the same one on each arrival.
//! Replay the *joint* values of rustc's fresh Boolean drop flags.
//! At a shared normal scope end, can all field drops be bypassed?
//! An enum in a field drops nothing either where the way to the scope end
//! has tested it and found a variant that owns nothing. Untested it counts
//! as dropped: its variant isn't known.
use super::*;

/// The projections of a place, fields (`false`) and variants (`true`).
fn steps(q: Place<'_>) -> Option<Vec<(bool, usize)>> {
    q.projection.iter().map(|e| match e {
        ProjectionElem::Field(i, _) => Some((false, i.index())),
        ProjectionElem::Downcast(_, v) => Some((true, v.index())),
        _ => None,
    }).collect()
}

/// An enum in the dropped value and what the path has found it to be.
struct Tested<'tcx> {
    steps: Vec<(bool, usize)>,
    adt: ty::AdtDef<'tcx>,
    args: ty::GenericArgsRef<'tcx>,
}

impl<'tcx> Tested<'tcx> {
    fn new(body: &Body<'tcx>, c: &Compiler<'_, 'tcx>, q: Place<'tcx>) -> Option<Self> {
        let ty::Adt(adt, args) = *q.ty(body, c.tcx).ty.kind() else { return None };
        adt.is_enum().then_some(Self { steps: steps(q)?, adt, args })
    }

    /// Whether nothing in the variant with this tag needs a drop.
    fn empty(&self, c: &Compiler<'_, 'tcx>, tag: u128) -> bool {
        !self.adt.has_dtor(c.tcx) && self.adt.discriminants(c.tcx).find(|(_, d)| d.val == tag).is_some_and(|(v, _)| {
            self.adt.variant(v).fields.iter().all(|f| !crate::facts::type_parts::field_ty(c.tcx, c.mir, f, self.args).needs_drop(c.tcx, c.mir.typing_env(c.tcx)))
        })
    }

    /// The tag of an `otherwise` edge, if only one variant is left for it.
    fn rest(&self, c: &Compiler<'_, 'tcx>, targets: &rustc_middle::mir::SwitchTargets) -> Option<u128> {
        let mut left = self.adt.discriminants(c.tcx).map(|(_, d)| d.val).filter(|v| targets.iter().all(|(t, _)| t != *v));
        left.next().filter(|_| left.next().is_none())
    }
}

impl<'tcx> Replay<'tcx> {
    pub(in super::super) fn aggregate(&self, c: &Compiler<'_, 'tcx>, p: &Proven) -> Option<bool> {
        let MarkWitness::Point(Cut::At(at)) = p.domain.witness else {
            return None;
        };
        let TerminatorKind::Drop { place: root, .. } = *c.term(at)? else {
            return None;
        };
        let local = root.as_local()?;
        let group = self.groups.get(&at)?;
        let mut flags = BTreeMap::new();
        let mut enums: Vec<Tested<'tcx>> = Vec::new();
        for &b in group {
            if self.body[b].is_cleanup {
                return None;
            }
            match &self.body[b].terminator().kind {
                TerminatorKind::SwitchInt { discr, .. } => {
                    let flag = discr.place()?.as_local()?;
                    if let Some(q) = self.tested(b, flag) {
                        if q.local != local { return None; }
                        enums.push(Tested::new(&self.body, c, q)?);
                        continue;
                    }
                    if flag.index() < c.mir.local_decls.len()
                        || !self.body.local_decls[flag].ty.is_bool()
                    {
                        return None;
                    }
                    let i = flags.len();
                    flags.entry(flag).or_insert(i);
                }
                TerminatorKind::Drop { place, .. }
                    if place.local == local
                        && !place.projection.is_empty()
                        && steps(*place).is_some()
                        && c.resource_type(*place) => enums.extend(Tested::new(&self.body, c, *place)),
                TerminatorKind::Goto { .. } => {}
                _ => return None,
            }
        }
        if flags.is_empty() && enums.is_empty() {
            return None;
        }
        // A pointer to the value could change a variant behind the test.
        if self.body.basic_blocks.iter().flat_map(|b| &b.statements).any(|s| matches!(&s.kind,
            StatementKind::Assign(a) if matches!(&a.1, Rvalue::Ref(_, BorrowKind::Mut { .. }, q) | Rvalue::RawPtr(_, q) if q.local == local))) {
            enums.clear();
        }
        let known = |q: Place<'tcx>| steps(q).filter(|_| q.local == local).and_then(|s| enums.iter().position(|e| e.steps == s));
        // An unassigned bit is unknown. Split on both outcomes in
        // that case. The flags are fresh scalar temporaries and have
        // only direct assignments from Boolean literals.
        let mut pending = vec![(BasicBlock::from_u32(0), vec![None; flags.len() + enums.len()], false)];
        let mut visited = BTreeSet::new();
        let mut reached = false;
        while let Some((bb, mut bits, mut dropped)) = pending.pop() {
            if !visited.insert((bb, bits.clone(), dropped)) {
                continue;
            }
            if visited.len() > 16384 {
                return None;
            }
            let data = &self.body[bb];
            for statement in &data.statements {
                if matches!(&statement.kind, StatementKind::Assign(a) if a.0.local == local)
                    || matches!(&statement.kind, StatementKind::SetDiscriminant { place, .. } if place.local == local)
                    || matches!(statement.kind, StatementKind::StorageLive(l) | StatementKind::StorageDead(l) if l == local)
                {
                    bits[flags.len()..].fill(None);
                }
                match &statement.kind {
                    StatementKind::Assign(a) => {
                        if let Some(&i) = flags.get(&a.0.local) {
                            let Rvalue::Use(Operand::Constant(k)) = &a.1 else {
                                return None;
                            };
                            bits[i] = Some(k.const_.try_to_scalar_int()?.to_bits_unchecked());
                        }
                    }
                    StatementKind::StorageDead(l) | StatementKind::StorageLive(l) => {
                        if let Some(&i) = flags.get(l) {
                            bits[i] = None
                        }
                    }
                    _ => (),
                }
            }
            let term = &data.terminator().kind;
            if matches!(term,TerminatorKind::Call{destination,..} if flags.contains_key(&destination.local))
            {
                return None;
            }
            if matches!(term, TerminatorKind::Call { destination, .. } if destination.local == local) {
                bits[flags.len()..].fill(None);
            }
            let inside = group.contains(&bb);
            let mut successors: Vec<_> = self.successors(bb).into_iter().map(|b| (b, None)).collect();
            if let TerminatorKind::SwitchInt { discr, targets } = term {
                if let Some(bit) = discr
                    .place()
                    .and_then(|v| v.as_local())
                    .and_then(|v| flags.get(&v))
                    .and_then(|&i| bits[i])
                {
                    successors = vec![(targets.target_for_value(bit), None)];
                } else if let Some(tag) = self.tuple_tag(c, bb, discr, local) {
                    successors = vec![(targets.target_for_value(tag), None)];
                } else if let Some(i) = discr.place().and_then(|v| v.as_local())
                    .and_then(|l| self.tested(bb, l)).and_then(known)
                {
                    let at = flags.len() + i;
                    if let Some(tag) = bits[at] {
                        successors = vec![(targets.target_for_value(tag), None)];
                    } else if inside {
                        dropped = true;
                    } else {
                        successors = targets.iter().map(|(tag, b)| (b, Some((at, tag))))
                            .chain([(targets.otherwise(), enums[i].rest(c, targets).map(|tag| (at, tag)))]).collect();
                    }
                }
            }
            dropped |= inside && matches!(term, TerminatorKind::Drop { place, .. }
                if !known(*place).is_some_and(|i| bits[flags.len() + i].is_some_and(|tag| enums[i].empty(c, tag))));
            for (next, found) in successors {
                if inside && !group.contains(&next) {
                    reached = true;
                    if !dropped {
                        return Some(false);
                    }
                }
                let mut bits = bits.clone();
                if let Some((at, tag)) = found { bits[at] = Some(tag); }
                pending.push((next, bits, dropped && group.contains(&next)));
            }
        }
        reached.then_some(true)
    }

    /// The place whose variant the switch on `flag` at the end of `bb` asks for.
    fn tested(&self, bb: BasicBlock, flag: Local) -> Option<Place<'tcx>> {
        self.body[bb].statements.iter().rev().find_map(|s| match &s.kind {
            StatementKind::Assign(a) if a.0.as_local() == Some(flag) => Some(&a.1),
            _ => None,
        }).and_then(|v| match v {
            Rvalue::Discriminant(q) => Some(*q),
            _ => None,
        })
    }

    // A constructor feeding a tuple can rule out a move on an
    // impossible match edge. Walk an uninterrupted chain of moves
    // to a single discriminant test. No aliases or projected writes.
    fn tuple_tag(
        &self,
        c: &Compiler<'_, 'tcx>,
        bb: BasicBlock,
        discr: &Operand<'tcx>,
        local: Local,
    ) -> Option<u128> {
        let data = &self.body[bb];
        let (last, mut statements) = data.statements.split_last()?;
        let StatementKind::Assign(test) = &last.kind else {
            return None;
        };
        let Rvalue::Discriminant(base) = test.1 else {
            return None;
        };
        let [ProjectionElem::Field(index, _)] = base.projection.as_slice() else {
            return None;
        };
        if base.local != local || discr.place() != Some(test.0) {
            return None;
        }
        let ty::Adt(adt, _) = *base.ty(&self.body, c.tcx).ty.kind() else {
            return None;
        };
        if !adt.is_enum() {
            return None;
        }
        let mut cursor = bb;
        let mut seen = BTreeSet::new();
        let mut field = Some(index.index());
        let mut src = local;
        while seen.insert(cursor) {
            for s in statements.iter().rev() {
                match &s.kind {
                    StatementKind::Assign(a) if a.0.local == src => {
                        if a.0.as_local() != Some(src) {
                            return None;
                        }
                        src = match &a.1 {
                            Rvalue::Use(Operand::Move(q)) => q.as_local()?,
                            Rvalue::Aggregate(kind, args)
                                if matches!(**kind, AggregateKind::Tuple) =>
                            {
                                let Operand::Move(q) = args.iter().nth(field.take()?)? else {
                                    return None;
                                };
                                q.as_local()?
                            }
                            Rvalue::Aggregate(kind, _) if field.is_none() => {
                                let AggregateKind::Adt(did, idx, ..) = **kind else {
                                    return None;
                                };
                                return (did == adt.did())
                                    .then(|| adt.discriminant_for_variant(c.tcx, idx).val);
                            }
                            _ => return None,
                        };
                    }
                    StatementKind::Assign(a) if matches!(&a.1,Rvalue::Ref(_,_,q)|Rvalue::RawPtr(_,q) if q.local==src) => {
                        return None
                    }
                    StatementKind::StorageLive(l) | StatementKind::StorageDead(l) if *l == src => {
                        return None
                    }
                    StatementKind::SetDiscriminant { place, .. } if place.local == src => {
                        return None
                    }
                    _ => (),
                }
            }
            let &[pred] = self.body.basic_blocks.predecessors()[cursor].as_slice() else {
                return None;
            };
            match self.body[pred].terminator().kind {
                TerminatorKind::Goto { target } if target == cursor => (),
                TerminatorKind::Call {
                    target: Some(next),
                    destination,
                    ..
                } if next == cursor && destination.local != src => (),
                _ => return None,
            }
            cursor = pred;
            statements = &self.body[pred].statements;
        }
        None
    }
}
