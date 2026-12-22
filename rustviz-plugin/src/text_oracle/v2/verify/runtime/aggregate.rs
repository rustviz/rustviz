//! The last field need not be the same one on each arrival.
//! Replay the *joint* values of rustc's fresh Boolean drop flags.
//! At a shared normal scope end, can all field drops be bypassed?
use super::*;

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
        for &b in group {
            if self.body[b].is_cleanup {
                return None;
            }
            match &self.body[b].terminator().kind {
                TerminatorKind::SwitchInt { discr, .. } => {
                    let flag = discr.place()?.as_local()?;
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
                        && place
                            .projection
                            .iter()
                            .all(|e| matches!(e, ProjectionElem::Field(..)))
                        && c.resource_type(*place) => {}
                TerminatorKind::Goto { .. } => {}
                _ => return None,
            }
        }
        if flags.is_empty() {
            return None;
        }
        // An unassigned bit is unknown. Split on both outcomes in
        // that case. The flags are fresh scalar temporaries and have
        // only direct assignments from Boolean literals.
        let mut pending = vec![(BasicBlock::from_u32(0), vec![None; flags.len()], false)];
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
            let mut successors = self.successors(bb);
            if let TerminatorKind::SwitchInt { discr, targets } = term {
                if let Some(bit) = discr
                    .place()
                    .and_then(|v| v.as_local())
                    .and_then(|v| flags.get(&v))
                    .and_then(|&i| bits[i])
                {
                    successors = vec![targets.target_for_value(bit)];
                } else if let Some(tag) = self.tuple_tag(c, bb, discr, local) {
                    successors = vec![targets.target_for_value(tag)];
                }
            }
            let inside = group.contains(&bb);
            dropped |= inside && matches!(term, TerminatorKind::Drop { .. });
            for next in successors {
                if inside && !group.contains(&next) {
                    reached = true;
                    if !dropped {
                        return Some(false);
                    }
                }
                pending.push((next, bits.clone(), dropped && group.contains(&next)));
            }
        }
        reached.then_some(true)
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
