//! A named iterator or mutable reference often has only a source
//! dot. Follow the move through the hidden argument of the implicit
//! IntoIterator call to give that dot its destination.
use super::*;

impl Compiler<'_, '_> {
    pub(super) fn for_binding(&self, call: Location, input: Local) -> Option<(Location, Local)> {
        let TerminatorKind::Call {
            func,
            args,
            destination,
            target: Some(ret),
            ..
        } = self.term(call)?
        else {
            return None;
        };
        let [arg] = args.as_ref() else {
            return None;
        };
        if arg.node.place()?.as_local()? != input
            || !matches!(self.passing(&arg.node), Some(Pass::Move))
            || !matches!(
                self.call_input(call, func, 0)?,
                Destination::Call { for_loop: true, .. }
            )
        {
            return None;
        }

        // Require the call result to initialize the actual receiver
        // of the compiler's Iterator::next. A method with a familiar
        // name, even an explicit .into_iter() in a for head, won't do.
        // PlaceMention examines the scrutinee without reading or
        // consuming it. Only skip that marker and storage bookkeeping
        // in the unique normal successor, up to its first assignment.
        if self.prev.get(&ret.start_location())?.as_slice() != [call]
            || self.definitions.get(&destination.as_local()?)?.as_slice() != [call]
        {
            return None;
        }
        let index = self.mir[*ret]
            .statements
            .iter()
            .position(|s| match &s.kind {
                StatementKind::StorageLive(l) if self.iterators.contains(l) => false,
                StatementKind::StorageDead(l) if *l == input => false,
                StatementKind::PlaceMention(q) if **q == *destination => false,
                _ => true,
            })?;
        let bind = Location {
            block: *ret,
            statement_index: index,
        };
        let (slot, Rvalue::Use(Operand::Move(value))) = self.assignment(bind)? else {
            return None;
        };
        let iter = slot.as_local()?;
        if value != destination
            || !self.iterators.contains(&iter)
            || self.definitions.get(&iter)?.as_slice() != [bind]
        {
            return None;
        }
        Some((bind, iter))
    }

    fn iterator_input(&self, p: &Proven) -> Option<(Local, Location, Local)> {
        let Fact::Consumed {
            source,
            recipient: None,
            replaced: false,
            macro_name: None,
            expansion_input: None,
            ..
        } = p.fact()
        else {
            return None;
        };
        let MarkWitness::Point(Cut::At(read)) = p.domain.witness else {
            return None;
        };
        let (tmp, Rvalue::Use(Operand::Move(src))) = self.assignment(read)? else {
            return None;
        };
        let local = src.as_local()?;
        if p.route() != [read]
            || source.id != PlaceId::local(local)
            || !self.mir.local_decls[local].is_user_variable()
            || !self.reachable.contains(&read)
        {
            return None;
        }

        // consumer requires an unnamed local with this sole definition,
        // a linear path and a unique first use of the intact value.
        let call = self.consumer(read, *tmp)?;
        let (_, iter) = self.for_binding(call, tmp.as_local()?)?;
        let ty = self.mir.local_decls[local].ty;
        (matches!(ty.kind(), ty::Ref(_, _, m) if m.is_mut())
            || self.tcx.erase_and_anonymize_regions(ty)
                == self
                    .tcx
                    .erase_and_anonymize_regions(self.mir.local_decls[iter].ty))
        .then_some((tmp.as_local()?, call, iter))
    }

    pub(super) fn for_operands(&self, proofs: &mut [Proven]) {
        if self.iterators.is_empty() {
            return;
        }
        // A separate transfer already supplies the destination.
        let arrows: BTreeSet<_> = proofs
            .iter()
            .filter_map(|p| {
                let Fact::Move { .. } = p.fact() else {
                    return None;
                };
                p.route().first().copied()
            })
            .collect();
        for p in proofs {
            if !matches!(p.fact(), Fact::Consumed { .. })
                || p.route().first().is_some_and(|read| arrows.contains(read))
            {
                continue;
            }
            if let Some((tmp, call, iter)) = self.iterator_input(p) {
                p.execution.iterator_input = Some(call);
                p.evidence.push_str(&format!(
                    "; move via {tmp:?} into for-loop IntoIterator at {call:?}, yielding {iter:?} for next"
                ));
            }
        }
    }
}
