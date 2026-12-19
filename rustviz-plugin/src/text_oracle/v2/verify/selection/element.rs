//! IndexMut borrows a collection. Reborrowing its result into a
//! binding creates another loan, with its own region and exit edge.
use super::*;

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
        // The last direct use identifies a dot. It is never the proof
        // that the reborrow ends. Check the complete region up to that
        // real edge and require the successor to be outside it.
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
        domain.mark = MarkRef::Operand(at);
        domain.witness = MarkWitness::Edge(at, to);
        let route = vec![s.issue, s.call, store, at];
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
            order: (limit.order.0, 5, l.index()),
            arm,
            cue: arm.and_then(|(x, y)| self.cue(x, y)),
            fact: Fact::End {
                loan,
                secondary: None,
                operand: None,
                returning: None,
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
