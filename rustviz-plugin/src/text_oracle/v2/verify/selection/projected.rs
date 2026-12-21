//! A borrow of the collection and a distinct Ref of a place below
//! the selected element. Only the first is an input to Index.
use super::{project::Access, *};

impl<'tcx> Compiler<'_, 'tcx> {
    pub(super) fn selected_member(&self, q: Place<'tcx>) -> bool {
        // The first dereference consumes the Index result. After
        // that, spell a field, or reborrow through references stored
        // in the element or a field. Never follow a raw pointer.
        if q.projection.len() < 2 {
            return false;
        }
        let mut indirect = false;
        for (parent, elem) in q.iter_projections().skip(1) {
            match elem {
                ProjectionElem::Field(..) if !indirect => {}
                ProjectionElem::Deref if parent.ty(self.mir, self.tcx).ty.is_ref() => {
                    indirect = true
                }
                _ => return false,
            }
        }
        true
    }

    fn projected_reference(
        &self,
        issue: Location,
        call: Location,
        loan: &Loan,
        callee: &str,
    ) -> Option<IndexPurpose> {
        let TerminatorKind::Call {
            func,
            args,
            destination,
            target: Some(bb),
            ..
        } = self.term(call)?
        else {
            return None;
        };
        let (store, q, true) = self.projected_operand(*destination, call)? else {
            return None;
        };
        if !self.selected_member(q) || self.mir[store.block].is_cleanup {
            return None;
        }
        let (dst, Rvalue::Ref(_, kind, _)) = self.assignment(store)? else {
            return None;
        };
        let holder = dst.as_local()?;
        let decl = &self.mir.local_decls[holder];
        if holder.index() <= self.mir.arg_count
            || self.names.contains_key(&holder)
            || decl.is_user_variable()
            || self.definitions.get(&holder)?.as_slice() != [store]
            || self.receiving_place(*dst).is_some()
        {
            return None;
        }
        let (_, Rvalue::Ref(_, first, base)) = self.assignment(issue)? else {
            return None;
        };
        match (loan.kind, first, kind) {
            (LoanKind::Shared, BorrowKind::Shared, BorrowKind::Shared) => {}
            (
                LoanKind::Mutable,
                BorrowKind::Mut { .. },
                BorrowKind::Mut {
                    kind: MutBorrowKind::Default,
                },
            ) => {}
            _ => return None,
        }
        let [_, key] = args.as_ref() else { return None };
        let index = self.index_operand(&key.node, call)?;
        let input = self.named(*base)?;
        if input != loan.source
            || !base
                .projection
                .iter()
                .all(|e| matches!(e, ProjectionElem::Field(..)))
            || self.callee(call, func)? != callee
            || self.operator_expression(call)? != format!("{}[{index}]", input.name)
        {
            return None;
        }
        self.run(issue, store)?;
        let target = self.indexed_target(q, store, Access::Reference(store))?;
        if target.route != [issue, call] {
            return None;
        }
        let selected = target.dest.id;
        Some(IndexPurpose {
            selection: Selection {
                input,
                issue,
                call,
                operation: ProjectionCall::Index,
                normal: bb.start_location(),
                store,
                final_input: selected.clone(),
                selected,
                reborrow: true,
                through: vec![],
            },
            recipient: Named {
                id: PlaceId::local(holder),
                ty: self.category(decl.ty),
                name: "a temporary".into(),
                components: vec![],
            },
        })
    }
}

impl Compiler<'_, '_> {
    // Several calls on a single row can have a dot for each borrow
    // occurrence but no individual argument arrow. Once the call slot
    // is known, follow this operator result to its temporary.
    pub(in super::super) fn name_indexed_temporaries(&self, out: &mut [Proven]) {
        // A relay through a stored reference already describes the
        // reborrow on the way to the next operator.
        let relayed: BTreeSet<_> = out
            .iter()
            .filter_map(|p| {
                let [issue, call, _, _] = p.route() else {
                    return None;
                };
                matches!(p.fact, Fact::Relay { .. }).then_some((*issue, *call))
            })
            .collect();
        for p in out {
            let [issue, call] = p.route.as_slice() else {
                continue;
            };
            let Fact::Borrow {
                loan,
                to:
                    Some(Destination::Call {
                        at,
                        argument: 1,
                        callee,
                        ..
                    }),
                usage: usage @ None,
                formatting: None,
            } = &mut p.fact
            else {
                continue;
            };
            if !matches!(p.domain.witness, MarkWitness::Point(Cut::At(i)) if i == *issue)
                || !matches!(
                    self.term(*call),
                    Some(TerminatorKind::Call {
                        call_source: CallSource::OverloadedOperator,
                        ..
                    })
                )
                || relayed.contains(&(*issue, *call))
                || loan.receiver.is_some()
                || loan.via.is_some()
                || loan.reborrow_through.is_some()
                || loan.index != self.issues.get(issue).copied()
                || *at != format!("{call:?}")
            {
                continue;
            }
            if let Some(purpose) = self.projected_reference(*issue, *call, loan, callee) {
                *usage = Some(BorrowUse::Index(purpose));
                continue;
            }
            if loan.kind != LoanKind::Shared {
                continue;
            }
            let Some((selection, recipient, method)) = self.operator(*issue) else {
                continue;
            };
            if selection.operation == ProjectionCall::Index
                && selection.call == *call
                && selection.input.id == loan.source.id
                && selection.reborrow
                && method == *callee
                && self
                    .assignment(selection.store)
                    .is_some_and(|(dst, _)| self.receiving_place(*dst).is_none())
            {
                *usage = Some(BorrowUse::Index(IndexPurpose {
                    selection,
                    recipient,
                }));
            }
        }
    }
}
