//! IndexMut borrows a collection. Reborrowing its result into a
//! binding creates another loan, with its own region and exit edge.
use super::{project::Access, *};

impl<'tcx> Compiler<'_, 'tcx> {
    pub(super) fn stable_collection(&self, local: Local, issue: Location) -> Option<()> {
        if self.shadowed.contains(&local) || self.exposed.contains(&local) {
            return None;
        }
        // In particular, v: &mut Vec<_> can be reassigned while the
        // element of the former *v is still borrowed.
        match self
            .definitions
            .get(&local)
            .map(Vec::as_slice)
            .unwrap_or_default()
        {
            [] if self.mir.args_iter().any(|p| p == local) => {}
            [def]
                if self.mir.local_decls[local].is_user_variable()
                    && !self.mir.args_iter().any(|p| p == local)
                    && def.dominates(issue, self.mir.basic_blocks.dominators()) => {}
            _ => return None,
        }
        Some(())
    }

    fn element_loan(&self, store: Location, holder: &Named) -> Option<(Selection, Loan)> {
        let (
            dest,
            Rvalue::Ref(
                _,
                BorrowKind::Mut {
                    kind: MutBorrowKind::Default,
                },
                q,
            ),
        ) = self.assignment(store)?
        else {
            return None;
        };
        if dest.as_local() != Some(holder.id.local) || q.projection[..] != [ProjectionElem::Deref] {
            return None;
        }
        let &[call] = self.definitions.get(&q.local)?.as_slice() else {
            return None;
        };
        let TerminatorKind::Call { func, args, .. } = self.term(call)? else {
            return None;
        };
        let [ptr, key] = args.as_ref() else {
            return None;
        };
        let &[issue] = self
            .definitions
            .get(&ptr.node.place()?.as_local()?)?
            .as_slice()
        else {
            return None;
        };
        let (s, recipient, _) = self.operator(issue)?;
        if s.call != call
            || s.store != store
            || !s.through.is_empty()
            || !s.reborrow
            || recipient != *holder
            || s.selected != PlaceId::new(self.tcx, *q)
            || !self.real_edge(call, s.normal)
        {
            return None;
        }

        // A user implementation can return an unrelated object. Only
        // name an element of this Vec for its standard usize operation.
        let (_, Rvalue::Ref(_, _, base)) = self.assignment(issue)? else {
            return None;
        };
        let ty = base.ty(self.mir, self.tcx).ty;
        if !ty
            .ty_adt_def()
            .is_some_and(|d| self.tcx.is_diagnostic_item(rustc_span::sym::Vec, d.did()))
            // Only compare Self here. The element may contain its own
            // references with fresh inference variables at the call.
            // The exit proof uses the original, unmodified loan region.
            || self.tcx.erase_and_anonymize_regions(func.const_fn_def()?.1.type_at(0))
                != self.tcx.erase_and_anonymize_regions(ty)
            || !matches!(base.projection.as_slice(), [] | [ProjectionElem::Deref])
        {
            return None;
        }
        self.stable_collection(base.local, issue)?;
        let label = self.indexed_expression(&s)?;
        let name = self.names.get(&base.local)?;
        let index = self.index_operand(&key.node, call)?;
        if label != format!("{name}[{index}]") {
            return None;
        }
        let mut loan = self.at_issue(store)?;
        if loan.kind != LoanKind::Mutable
            || loan.index.is_none()
            || loan.receiver.as_ref() != Some(holder)
            || loan.source.id != s.selected
        {
            return None;
        }
        // Preserve *destination, the BorrowIndex and the region of the
        // element. Only its spelling comes from the supplying operation.
        loan.source = self.name_projection(*q, 1, label)?;
        Some((s, loan))
    }

    fn element_end(&self, limit: &Proven, existing: &[Proven]) -> Option<Proven> {
        let Fact::DirectLimit {
            holder,
            limit: kind,
            exposed: false,
        } = &limit.fact
        else {
            return None;
        };
        let MarkWitness::Point(Cut::At(site)) = limit.domain.witness else {
            return None;
        };
        let l = holder.id.local;
        if holder.ty != Category::MutRef
            || !holder.id.projection.is_empty()
            || self.shadowed.contains(&l)
            || self.mir[site.block].is_cleanup
        {
            return None;
        }
        let &[store] = self.definitions.get(&l)?.as_slice() else {
            return None;
        };
        let at = match kind {
            ReferenceLimitKind::Current => site,
            ReferenceLimitKind::Unread if site == store => {
                // A let check can keep the region live one instruction
                // past the store, even when the binding has no reads.
                let next = site.successor_within_block();
                let StatementKind::FakeRead(read) = &self.mir[next.block]
                    .statements
                    .get(next.statement_index)?
                    .kind
                else {
                    return None;
                };
                if !matches!(read.0, FakeReadCause::ForLet(None)) || read.1.as_local() != Some(l) {
                    return None;
                }
                next
            }
            _ => return None,
        };
        let &[to] = self.next.get(&at)?.as_slice() else {
            return None;
        };
        let (s, loan) = self.element_loan(store, holder)?;
        self.element_release(
            limit,
            existing,
            loan,
            vec![s.issue, s.call, store, at],
            (at, to),
            None,
        )
    }

    // A call through a stored reference may have *three* mutable
    // loans live at the call: the collection, the element, and the
    // method receiver. An explicit field argument has the analogous
    // intermediate Ref in an anonymous local. Use the collection's
    // existing dot only when this exact reborrow supplies this call.
    fn element_call_end(&self, end: &Proven, existing: &[Proven]) -> Option<Proven> {
        let Fact::End {
            loan: outer,
            returning: Some(CallEnd::Named(callee)),
            secondary: None,
            possible: None,
            link: None,
            guard_end: None,
            ..
        } = end.fact()
        else {
            return None;
        };
        let MarkWitness::Edge(at, to) = end.domain.witness else {
            return None;
        };
        if end.expansion.is_some() || end.capture.is_some() {
            return None;
        }
        let (loan, route) = self.returned_element(outer, callee, at, to)?;
        self.element_release(
            end,
            existing,
            loan,
            route,
            (at, to),
            Some(CallEnd::Named(callee.clone())),
        )
    }

    fn returned_element(
        &self,
        outer: &Loan,
        callee: &str,
        at: Location,
        to: Location,
    ) -> Option<(Loan, Vec<Location>)> {
        if outer.kind != LoanKind::Mutable
            || outer.receiver.is_some()
            || outer.via.is_some()
            || self.mir[at.block].is_cleanup
            || self.mir.source_info(at).span.from_expansion()
        {
            return None;
        }
        let TerminatorKind::Call {
            func,
            args,
            target: Some(next),
            call_source: CallSource::Normal,
            ..
        } = self.term(at)?
        else {
            return None;
        };
        let Operand::Move(arg) = args.first()?.node else {
            return None;
        };
        let reserve = self.prior_value(arg, at, true)?;
        let (
            slot,
            Rvalue::Ref(
                _,
                BorrowKind::Mut {
                    kind: MutBorrowKind::TwoPhaseBorrow,
                },
                via,
            ),
        ) = self.assignment(reserve)?
        else {
            return None;
        };
        if next.start_location() != to
            || self.callee(at, func)? != callee
            || *slot != arg
            || !self.activated_input(reserve, arg)
            || via.projection[..] != [ProjectionElem::Deref]
            || self.exposed.contains(&via.local)
            || self.shadowed.contains(&via.local)
        {
            return None;
        }
        let &[store] = self.definitions.get(&via.local)?.as_slice() else {
            return None;
        };
        let (
            holder,
            Rvalue::Ref(
                _,
                BorrowKind::Mut {
                    kind: MutBorrowKind::Default,
                },
                place,
            ),
        ) = self.assignment(store)?
        else {
            return None;
        };
        if holder.as_local() != Some(via.local) || self.mir.source_info(store).span.from_expansion()
        {
            return None;
        }
        self.run(store, reserve)?;
        let target = self.indexed_target(*place, store, Access::Reference(store))?;
        let &[issue, index] = target.route.as_slice() else {
            return None;
        };
        let (_, Rvalue::Ref(_, _, base)) = self.assignment(issue)? else {
            return None;
        };
        self.stable_collection(base.local, issue)?;
        let mut loan = self.at_issue(store)?;
        // Anonymous reborrows of the index result itself are covered
        // by the scratch autoref rule. A field is a distinct place.
        match place.projection.as_slice() {
            [ProjectionElem::Deref] if loan.receiver.is_some() => {}
            [ProjectionElem::Deref, ProjectionElem::Field(..)] => {}
            _ => return None,
        }
        if !matches!(base.projection.as_slice(), [] | [ProjectionElem::Deref])
            || self.named(*base)? != outer.source
            || outer.index != Some(*self.issues.get(&issue)?)
            || !self.ends(issue, outer, at, to)
            || loan.kind != LoanKind::Mutable
            || loan.source.id != target.dest.id
            || loan.index != Some(*self.issues.get(&store)?)
        {
            return None;
        }
        loan.source = target.dest;
        Some((loan, vec![issue, index, store, reserve, at]))
    }

    // The indexed loan has a scratch MIR root. Rebind it to a vector
    // column only by replaying the chain from the precise parent issue.
    // The dot must itself carry the returned parent loan on this edge.
    pub(in super::super) fn indexed_release_parent(
        &self,
        p: &Proven,
        column: Local,
    ) -> Option<usize> {
        let Fact::End {
            loan,
            returning: Some(CallEnd::Named(callee)),
            ..
        } = p.fact()
        else {
            return None;
        };
        let MarkWitness::Edge(at, to) = p.domain.witness else {
            return None;
        };
        let &[issue, _, store, _, _] = p.route() else {
            return None;
        };
        let outer = self.at_issue(issue)?;
        if outer.source.id.local != column || !p.context.contains(&Cut::At(store)) {
            return None;
        }
        let (inner, route) = self.returned_element(&outer, callee, at, to)?;
        (inner == *loan && route == p.route() && self.ends(store, loan, at, to))
            .then_some(outer.index?)
    }

    fn element_release(
        &self,
        limit: &Proven,
        existing: &[Proven],
        loan: Loan,
        route: Vec<Location>,
        (at, to): (Location, Location),
        returning: Option<CallEnd>,
    ) -> Option<Proven> {
        let store = *route.get(2)?;
        // Neither a last direct use nor the end of a related borrow
        // proves this exit. Check the complete region up to that real
        // edge and require the successor to be outside it.
        if !self.real_edge(at, to)
            || !self.ends(store, &loan, at, to)
            || existing.iter().any(|p| {
                p.domain.witness == MarkWitness::Edge(at, to)
                    && matches!(&p.fact,Fact::End{loan:other,..} if other.index==loan.index)
            })
        {
            return None;
        }
        let mut domain = limit.domain.clone();
        if returning.is_none() {
            domain.mark = MarkRef::Operand(at);
        }
        domain.witness = MarkWitness::Edge(at, to);
        let mut evidence = route
            .iter()
            .map(|&step| {
                Some(format!(
                    "{step:?} {}",
                    self.raw.mir.steps.get(&loc(step))?.stmt
                ))
            })
            .collect::<Option<Vec<_>>>()?
            .join(" → ");
        evidence.push_str(&format!(
            "; region '?{} exits on {at:?} -> {to:?}",
            loan.region
        ));
        let arm = self.branch(at);
        Some(Proven {
            execution: Default::default(),
            node: limit.node,
            domain,
            context: vec![Cut::At(store), Cut::OnEdge(at, to)],
            route,
            evidence,
            order: (
                limit.order.0,
                5,
                loan.receiver
                    .as_ref()
                    .map_or(loan.index?, |h| h.id.local.index()),
            ),
            arm,
            cue: arm.and_then(|(x, y)| self.cue(x, y)),
            fact: Fact::End {
                loan,
                secondary: None,
                operand: None,
                returning,
                link: None,
                possible: None,
                purpose: None,
                guard_end: None,
            },
            both: None,
            expansion: None,
            capture: None,
            departure: None,
            last_read: None,
            approach: None,
            contrast: None,
        })
    }

    pub(in super::super) fn element_ends(&self, out: &mut Vec<Proven>) {
        for i in 0..out.len() {
            if let Some(end) = self.element_call_end(&out[i], out) {
                out.push(end);
            }
            if let Some(end) = self.element_end(&out[i], out) {
                // Until layout, the normal write, release and scope
                // may have separate nodes. Certify the actual store
                // so the existing dot ordering can keep the write
                // before its outgoing edge on a shared dot.
                let assignment = match out[i].domain.witness {
                    MarkWitness::Point(Cut::At(site)) => {
                        self.assignment(site).map(|(lhs, _)| (site, lhs))
                    }
                    _ => None,
                };
                if let Some((site, lhs)) = assignment {
                    let id = PlaceId::new(self.tcx, *lhs);
                    for step in &mut *out {
                        if step.domain.witness == MarkWitness::Point(Cut::At(site))
                            && matches!(&step.fact, Fact::WriteThrough {dest,..} | Fact::Store {dest,..} if dest.id==id)
                        {
                            step.execution.write_steps = self.run_through(site);
                        }
                    }
                }
                out.push(end)
            }
        }
    }
}
