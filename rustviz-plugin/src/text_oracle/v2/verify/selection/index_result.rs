//! Follow the *returned* reference separately from the loan supplied to
//! Index or IndexMut. Keep its use on the same normal visit as the mark.
use super::*;

mod words;

pub(in super::super::super) enum IndexResult {
    Write(String),
    Copy {
        element: Option<String>,
        to: Recipient,
    },
}

pub(in super::super::super) enum Recipient {
    Argument { callee: String, number: usize },
    Store(String),
    Update(String),
}

impl<'tcx> Compiler<'_, 'tcx> {
    pub(in super::super) fn describe_index_result(&self, p: &mut Proven) {
        let MarkWitness::Point(Cut::At(at)) = p.domain.witness else {
            return;
        };
        if p.expansion.is_some() || self.mir[at.block].is_cleanup {
            return;
        }
        let (result, steps) = match (p.fact(), p.route()) {
            (Fact::IndirectWrite { .. }, [_, call, ..]) => {
                let Some(name) = self.index_write_result(p.fact(), p.route(), at) else {
                    return;
                };
                (IndexResult::Write(name), vec![*call])
            }
            (
                Fact::Borrow {
                    loan,
                    to:
                        Some(Destination::Call {
                            argument: 1,
                            at: site,
                            ..
                        }),
                    usage: None,
                    formatting: None,
                },
                [issue, call],
            ) if at == *issue && *site == format!("{call:?}") => {
                let Some(result) = self.index_copy_result(loan, at, *call) else {
                    return;
                };
                result
            }
            _ => return,
        };
        for step in steps {
            let stmt = &self.raw.mir.steps[&loc(step)].stmt;
            p.evidence.push_str(&format!(" → {step:?} {stmt}"));
        }
        p.execution.index_result = Some(Box::new(result));
    }

    // index_write already checked the standard Vec<..> implementation
    // with a usize operand, the unique unexposed result and, when
    // applicable, the elaborated replacement drop. Require the operator
    // itself and the very same *result on the normal edge to the write.
    fn index_write_result(
        &self,
        fact: &Fact,
        route: &[Location],
        store: Location,
    ) -> Option<String> {
        let Fact::IndirectWrite {
            via,
            slot,
            anchor,
            replaced: None,
        } = fact
        else {
            return None;
        };
        let call = match (via, route) {
            (WriteRoute::Indexed(None), [_, call, at]) if store == *at => *call,
            (WriteRoute::ReplacedElement { drop, .. }, [_, call, old, at])
                if drop == old && store == *at =>
            {
                *call
            }
            _ => return None,
        };
        let TerminatorKind::Call {
            call_source: CallSource::OverloadedOperator,
            destination,
            target: Some(bb),
            ..
        } = self.term(call)?
        else {
            return None;
        };
        let (target, _) = self.assignment(store)?;
        if destination.as_local()? != target.local
            || target.projection[..] != [ProjectionElem::Deref]
            || PlaceId::new(self.tcx, *target) != *slot
            || !matches!(destination.ty(self.mir, self.tcx).ty.kind(), ty::Ref(_, _, m) if m.is_mut())
            || self.shadowed.contains(&anchor.id.local)
            || !self.real_edge(call, bb.start_location())
        {
            return None;
        }
        self.operator_expression(call)
    }

    fn index_copy_result(
        &self,
        loan: &Loan,
        issue: Location,
        call: Location,
    ) -> Option<(IndexResult, Vec<Location>)> {
        let (receiver, Rvalue::Ref(_, BorrowKind::Shared, src)) = self.assignment(issue)? else {
            return None;
        };
        let TerminatorKind::Call {
            func,
            args,
            destination,
            target: Some(bb),
            call_source: CallSource::OverloadedOperator,
            ..
        } = self.term(call)?
        else {
            return None;
        };
        let [input, key] = args.as_ref() else {
            return None;
        };
        let (def, types) = func.const_fn_def()?;
        let ty = src.ty(self.mir, self.tcx).ty;
        if self.tcx.trait_of_assoc(def)? != self.tcx.lang_items().index_trait()?
            || types.type_at(0) != ty
            || loan.kind != LoanKind::Shared
            || loan.index? != *self.issues.get(&issue)?
            || loan.issue != format!("{issue:?}")
            || loan.source.id != PlaceId::new(self.tcx, *src)
            || loan.receiver.is_some()
            || loan.via.is_some()
            || loan.reborrow_through.is_some()
            || self.shadowed.contains(&src.local)
            || !matches!(input.node,Operand::Move(q) if q == *receiver)
            || !matches!(destination.ty(self.mir, self.tcx).ty.kind(), ty::Ref(_, _, m) if !m.is_mut())
            || self.consumer(issue, *receiver)? != call
            || !self.real_edge(call, bb.start_location())
            || self.mir.source_info(call).span.from_expansion()
        {
            return None;
        }
        // projected_use requires a single dereference and a Copy type.
        // A named assignment, a reborrow or a merge is not a direct
        // delivery from this scratch local.
        let (read, _, false) = self.projected_use(*destination, call)? else {
            return None;
        };
        let (value, Rvalue::Use(Operand::Copy(_))) = self.assignment(read)? else {
            return None;
        };
        let send = self.consumer(read, *value)?;
        if self.exposed.contains(&value.as_local()?)
            || self.mir.source_info(read).span.from_expansion()
            || self.mir.source_info(send).span.from_expansion()
        {
            return None;
        }
        self.run(issue, send)?;
        let mut steps = vec![read, send];
        let to = if self.term(send).is_some() {
            self.copied_argument(*value, read, send)?
        } else {
            self.copied_rhs(*value, send, &mut steps)?
        };
        // Use only the checked subscript of a standard Vec. A HashMap
        // takes a reference as a key and a computed key may not have
        // a stable spelling. The dereferenced Copy still has a proof.
        let adt = ty.ty_adt_def()?.did();
        let element = if self.tcx.is_diagnostic_item(rustc_span::sym::Vec, adt)
            && matches!(
                key.node.ty(self.mir, self.tcx).kind(),
                ty::Uint(ty::UintTy::Usize)
            ) {
            self.operator_expression(call)
        } else if self
            .tcx
            .is_diagnostic_item(rustc_span::Symbol::intern("HashMap"), adt)
        {
            None
        } else {
            return None;
        };
        Some((IndexResult::Copy { element, to }, steps))
    }

    fn copied_argument(
        &self,
        value: Place<'tcx>,
        read: Location,
        send: Location,
    ) -> Option<Recipient> {
        let TerminatorKind::Call {
            args,
            func,
            call_source: CallSource::Normal,
            ..
        } = self.term(send)?
        else {
            return None;
        };
        let (def, _) = func.const_fn_def()?;
        let i = args
            .iter()
            .position(|a| matches!(a.node, Operand::Move(p) if p == value))?;
        if !matches!(
            self.tcx.def_kind(def),
            rustc_hir::def::DefKind::Fn | rustc_hir::def::DefKind::AssocFn
        ) || !args[i].span.source_equal(self.mir.source_info(read).span)
            || args[i].span.is_dummy()
            || args[i].span.from_expansion()
        {
            return None;
        }
        // Only a method call has an implicit receiver. In particular,
        // Vec::insert(&mut v, 0, src[1]) passes src[1] as argument 3.
        let number = if self.written_path(send, def).is_some() {
            i + 1
        } else {
            self.method_argument(send, i, def)?
        };
        Some(Recipient::Argument {
            callee: self.tcx.opt_item_name(def)?.to_string(),
            number,
        })
    }

    fn copied_rhs(
        &self,
        value: Place<'tcx>,
        send: Location,
        steps: &mut Vec<Location>,
    ) -> Option<Recipient> {
        let (lhs, rhs) = self.assignment(send)?;
        let store = match rhs {
            Rvalue::Use(Operand::Move(p)) if *p == value => send,
            // x[i] += y[j] adds the copy to the old *slot. Only
            // the sum (field 0) is written after the overflow check.
            Rvalue::BinaryOp(BinOp::AddWithOverflow, pair) if matches!(pair.1, Operand::Copy(p) if p == value) =>
            {
                let check = send.successor_within_block();
                let TerminatorKind::Assert {
                    cond,
                    expected: false,
                    target,
                    ..
                } = self.term(check)?
                else {
                    return None;
                };
                let store = target.start_location();
                let (dst, Rvalue::Use(Operand::Move(sum))) = self.assignment(store)? else {
                    return None;
                };
                let flag = cond.place()?;
                let tmp = lhs.as_local()?;
                if !matches!(pair.0, Operand::Copy(old) if old == *dst)
                    || flag.local != tmp
                    || sum.local != tmp
                    || !matches!(&flag.projection[..], [ProjectionElem::Field(f,_)] if f.index() == 1)
                    || !matches!(&sum.projection[..], [ProjectionElem::Field(f,_)] if f.index() == 0)
                    || self.definitions.get(&tmp)?.as_slice() != [send]
                    || self.exposed.contains(&tmp)
                {
                    return None;
                }
                self.run(send, store)?;
                steps.extend([check, store]);
                store
            }
            _ => return None,
        };
        let (fact, route, _) = self.indirect_write(store)?;
        let label = self.index_write_result(&fact, &route, store)?;
        if send == store {
            Some(Recipient::Store(label))
        } else {
            Some(Recipient::Update(label))
        }
    }
}
