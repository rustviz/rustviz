//! Attach a tracking cut to the occurrence that supplies this reference.
//! A move, an arm that borrows directly, and an indexed field have
//! different steps. In all three cases the scratch local is anonymous.
use super::*;

impl<'tcx> Compiler<'_, 'tcx> {
    // The two arms of an inner choice can rejoin before the assignment
    // to the binding. The other writer to this binding takes the other outer
    // arm directly. Keep both guards, including the one before the join.
    pub(in super::super) fn qualify_joined_reborrow(
        &self,
        state: &mut state::State<'_, 'tcx>,
        out: &mut [Proven],
    ) {
        for i in 0..out.len() {
            let p = &out[i];
            if p.arm.is_some() || p.cue.is_some() || p.contrast.is_some() || p.both.is_some() {
                continue;
            }
            let Fact::Store {
                dest,
                origin: None,
                stored: None,
                iterator: false,
            } = p.fact()
            else {
                continue;
            };
            let MarkWitness::Point(Cut::At(at)) = p.domain.witness else {
                continue;
            };
            let Some((target, Rvalue::Ref(_, _, src))) = self.assignment(at) else {
                continue;
            };
            if target.as_local() != Some(dest.id.local)
                || !dest.id.projection.is_empty()
                || !matches!(src.projection.as_ref(), [ProjectionElem::Deref])
                || self.names.contains_key(&src.local)
                || !self
                    .definitions
                    .get(&src.local)
                    .is_some_and(|v| v.len() > 1)
                || !self
                    .definitions
                    .get(&target.local)
                    .is_some_and(|v| v.len() == 2)
                || p.expansion.is_some()
                || !self.reachable.contains(&at)
            {
                continue;
            }
            let Some(edges) = self.entering_cuts(at.block) else {
                continue;
            };
            let &[(test, leg)] = edges.as_slice() else {
                continue;
            };
            let Some(cue @ Cue::Boolean { .. }) = self.cue(test, leg) else {
                continue;
            };
            if self.prerequisites(test).is_some_and(|v| v.is_empty())
                && self.forces_test(leg.block, at.block)
                && self.setup_dominates(leg, at)
                && self.definitions[&target.local].iter().any(|&other| {
                    other != at
                        && self.branch(other).is_some_and(|(split, to)| {
                            split == test && to != leg && self.real_edge(test, to)
                        })
                })
                && matches!(
                    state.intermediate_cut(self, p),
                    Some((IntermediateCut::Receipt, _))
                )
            {
                out[i].arm = Some((test, leg));
                out[i].cue = Some(cue);
            }
        }
    }

    // When the joined value is used for a named aggregate or a further
    // reborrow, cover the inner kill on its own lending arm. The final
    // binding may be fed by other arms with no such kill.
    pub(super) fn direct_join(&self, issue: Location, item: Place<'tcx>) -> bool {
        let term = self.mir.terminator_loc(issue.block);
        let Some(TerminatorKind::Goto { target }) = self.term(term) else {
            return false;
        };
        if !self.real_edge(term, target.start_location())
            || !self
                .prev
                .get(&target.start_location())
                .is_some_and(|v| v.len() > 1)
        {
            return false;
        }
        for (i, stmt) in self.mir[*target].statements.iter().enumerate() {
            if matches!(stmt.kind,StatementKind::StorageDead(x) if x!=item.local) {
                continue;
            }
            let Some((to, rv)) = self.assignment(Location {
                block: *target,
                statement_index: i,
            }) else {
                return false;
            };
            if !to.as_local().is_some_and(|l| self.names.contains_key(&l)) {
                return false;
            }
            return match rv {
                Rvalue::Ref(_, _, source) => {
                    source.local == item.local
                        && matches!(source.projection.as_ref(), [ProjectionElem::Deref])
                }
                Rvalue::Aggregate(_, args) => {
                    args.len() == 1
                        && matches!(args.iter().next(),Some(Operand::Move(p)) if *p==item)
                }
                _ => false,
            };
        }
        false
    }

    pub(super) fn selected_reborrow(
        &self,
        p: &Proven,
        loan: &Loan,
        at: Location,
    ) -> Option<Location> {
        if p.arm.is_none()
            || p.cue.is_none()
            || loan.receiver.is_some()
            || loan.kind != LoanKind::Mutable
            || loan.needs_mut.as_ref() != Some(&loan.source.name)
            || !loan.source.id.projection.is_empty()
            || loan.index != self.issues.get(&at).copied()
            || loan.index.is_none()
        {
            return None;
        }
        let (base, Rvalue::Ref(_, _, lender)) = self.assignment(at)? else {
            return None;
        };
        let issue = at.successor_within_block();
        let (item, Rvalue::Ref(_, BorrowKind::Mut { .. }, source)) = self.assignment(issue)? else {
            return None;
        };
        if self.names.contains_key(&item.as_local()?)
            || source.local != base.as_local()?
            || self.definitions.get(&source.local)?.as_slice() != [at]
            || PlaceId::new(self.tcx, *lender) != loan.source.id
            || !matches!(source.projection.as_ref(), [ProjectionElem::Deref])
            || self.definitions.get(&item.local)?.len() < 2
            || !self.direct_join(issue, *item)
            || self.inserted_reference(issue, *item)?
        {
            return None;
        }
        Some(issue)
    }

    pub(super) fn moved_reborrow(
        &self,
        p: &Proven,
        d: &Delivery,
        at: Location,
    ) -> Option<Location> {
        let ItemOrigin::Binding {
            place,
            mode: Pass::Move,
        } = &d.origin
        else {
            return None;
        };
        let Recipient::Binding { root, .. } = &d.destination else {
            return None;
        };
        let &[read, issue, store] = p.route() else {
            return None;
        };
        let (base, Rvalue::Use(Operand::Move(src))) = self.assignment(read)? else {
            return None;
        };
        let (item, Rvalue::Ref(_, BorrowKind::Mut { .. }, source)) = self.assignment(issue)? else {
            return None;
        };
        let (dest, Rvalue::Aggregate(_, args)) = self.assignment(store)? else {
            return None;
        };
        if at != read
            || at != d.read
            || read.block != issue.block
            || read.statement_index >= issue.statement_index
            || PlaceId::new(self.tcx, *src) != place.id
            || d.input.as_ref()? != &place.id
            || place.ty != Category::MutRef
            || d.reborrow.as_ref()? != &format!("{issue:?}")
            || !matches!(d.parcel, Some(Parcel::Pending { .. }))
            || base.as_local()? != source.local
            || !matches!(source.projection.as_ref(), [ProjectionElem::Deref])
            || self.definitions.get(&base.local)?.as_slice() != [read]
            || self.names.contains_key(&item.as_local()?)
            || dest.as_local()? != root.local
            || args.len() != 1
            || !matches!(args.iter().next(),Some(Operand::Move(v)) if v==item)
            || !self.direct_join(issue, *item)
            || self.inserted_reference(issue, *item)?
        {
            return None;
        }
        Some(issue)
    }

    // The normal edge of IndexMut supplies the base of a field Ref.
    // Two further Refs lead to _0. The last cut is independently
    // certified by reference_outputs on the same Handoff.
    pub(super) fn indexed_field_cut(
        &self,
        p: &Proven,
        d: &Delivery,
        at: Location,
    ) -> Option<Location> {
        let &[call, field, mid, end] = p.route() else {
            return None;
        };
        let ItemOrigin::Borrow {
            source,
            issue,
            kind: LoanKind::Mutable,
            ..
        } = &d.origin
        else {
            return None;
        };
        let Some(TerminatorKind::Call {
            func,
            destination,
            target: Some(target),
            ..
        }) = self.term(call)
        else {
            return None;
        };
        let (a, Rvalue::Ref(_, BorrowKind::Mut { .. }, from)) = self.assignment(field)? else {
            return None;
        };
        let (b, Rvalue::Ref(_, BorrowKind::Mut { .. }, first)) = self.assignment(mid)? else {
            return None;
        };
        let (ret, Rvalue::Ref(_, BorrowKind::Mut { .. }, last)) = self.assignment(end)? else {
            return None;
        };
        if d.source_side
            || end != *issue
            || end != at
            || end != d.read
            || p.execution.operator_place.is_none()
            || p.arm.is_some()
            || p.cue.is_some()
            || ret.as_local()? != RETURN_PLACE
            || self.tcx.trait_of_assoc(func.const_fn_def()?.0)?
                != self.tcx.lang_items().index_mut_trait()?
            || *target != field.block
            || !self.real_edge(call, target.start_location())
            || self.prev.get(&target.start_location())?.as_slice() != [call]
            || from.local != destination.as_local()?
            || !matches!(
                from.projection.as_ref(),
                [ProjectionElem::Deref, ProjectionElem::Field(..)]
            )
            || PlaceId::new(self.tcx, *from) != source.id
            || self.definitions.get(&from.local)?.as_slice() != [call]
            || !matches!(first.projection.as_ref(), [ProjectionElem::Deref])
            || a.as_local()? != first.local
            || !matches!(last.projection.as_ref(), [ProjectionElem::Deref])
            || b.as_local()? != last.local
            || self.definitions.get(&a.local)?.as_slice() != [field]
            || self.definitions.get(&b.local)?.as_slice() != [mid]
            || self.names.contains_key(&a.local)
            || self.names.contains_key(&b.local)
            || self.straight(field, mid)? != 1
            || self.straight(mid, end)? == 0
        {
            return None;
        }
        Some(field)
    }
}
