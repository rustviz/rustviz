//! A guard can borrow a pattern reference, rather than the matched
//! field itself. A later borrow for Clone is conditional on success.
use super::*;

struct RefRetry {
    borrow: usize,
    current: usize,
    failed: usize,
    line: usize,
    proof: String,
}

impl Compiler<'_, '_> {
    pub(super) fn guard_payload(&self, p: &Proven) -> Option<PlaceId> {
        let Fact::Borrow {
            loan,
            usage: Some(BorrowUse::Guard { slot, .. }),
            ..
        } = p.fact()
        else {
            return None;
        };
        if loan.source.ty == Category::Value {
            return Some(loan.source.id.clone());
        }
        let LocalInfo::User(BindingForm::RefForGuard(dst)) =
            self.mir.local_decls[slot.local].local_info()
        else {
            return None;
        };
        let MarkWitness::Point(Cut::At(start)) = p.domain.witness else {
            return None;
        };
        let (tmp, Rvalue::Ref(_, BorrowKind::Shared, from)) = self.assignment(start)? else {
            return None;
        };
        let &[bind] = self.definitions.get(dst)?.as_slice() else {
            return None;
        };
        let (holder, Rvalue::Ref(_, BorrowKind::Shared, field)) = self.assignment(bind)? else {
            return None;
        };
        (loan.source.ty == Category::SharedRef
            && loan.source.id == PlaceId::local(*dst)
            && holder.as_local() == Some(*dst)
            && from.as_local() == Some(*dst)
            && tmp.as_local() == Some(slot.local)
            && bind.block == start.block
            && bind.statement_index < start.statement_index
            && self.reachable.contains(&bind))
        .then(|| PlaceId::new(self.tcx, *field))
    }

    pub(in super::super) fn clone_retries(
        &self,
        out: &mut [Proven],
        nodes: &[roxmltree::Node<'_, '_>],
        rows: &marks::Rows,
    ) {
        let edits = out
            .iter()
            .filter_map(|p| self.clone_retry(out, p, nodes, rows))
            .collect::<Vec<_>>();
        for change in edits {
            let claims = [
                (change.borrow, PassHeading::Where),
                (change.current, PassHeading::Where),
                (change.failed, PassHeading::GuardFailed(change.line)),
            ];
            // Both last-use statements concern the same reference.
            // If any sentence would overflow, leave the dot alone.
            let mut fits = true;
            for (i, heading) in claims {
                let p = &mut out[i];
                p.execution.pass_heading = Some(heading);
                let (text, brief) = templates::render(p);
                fits &= [text, brief]
                    .iter()
                    .all(|s| s.split_whitespace().count() <= 25);
            }
            for (i, _) in claims {
                if fits {
                    out[i].evidence.push_str(&change.proof);
                } else {
                    out[i].execution.pass_heading = None;
                }
            }
        }
    }

    fn clone_retry(
        &self,
        out: &[Proven],
        view: &Proven,
        nodes: &[roxmltree::Node<'_, '_>],
        rows: &marks::Rows,
    ) -> Option<RefRetry> {
        let Fact::Borrow {
            loan,
            usage: Some(BorrowUse::Guard { .. }),
            ..
        } = view.fact()
        else {
            return None;
        };
        let target = &loan.source;
        if target.ty != Category::SharedRef || !target.id.projection.is_empty() {
            return None;
        }
        let which = view.execution.guard_attempt?;
        let hir::Node::Expr(m) = self.tcx.hir_node(which.branch) else {
            return None;
        };
        let ExprKind::Match(_, arms, hir::MatchSource::Normal) = m.kind else {
            return None;
        };
        let arm = arms.get(which.index)?;
        if arm.body.span.from_expansion() || arm.pat.span.from_expansion() {
            return None;
        }
        // Candidate nodes still include synthetic sites. Match each use
        // by its local and exact cut before the final dot is selected.
        let choose = |q: &Proven| {
            !q.execution.terminal_pass
                && q.execution.pass_heading.is_none()
                && q.execution.guard_exits.is_none()
        };
        let (borrow,p)=one(out.iter().enumerate().filter(|(_,q)|choose(q)
            && matches!(q.fact(),Fact::Borrow{loan,usage:None,..} if
                loan.kind==LoanKind::Shared && loan.reborrow_through.as_ref().is_some_and(|h|h.id==target.id) && loan.source.id.local==target.id.local &&
                matches!(loan.source.id.projection.as_slice(),[crate::facts::EndProjection::Deref]))))?;
        let MarkWitness::Point(Cut::At(at)) = p.domain.witness else {
            return None;
        };
        let (temp, Rvalue::Ref(_, BorrowKind::Shared, from)) = self.assignment(at)? else {
            return None;
        };
        let ty::Adt(adt, ..) = from.ty(self.mir, self.tcx).ty.kind() else {
            return None;
        };
        let call = self.mir.terminator_loc(at.block);
        let TerminatorKind::Call {
            func,
            args,
            target: Some(returned),
            ..
        } = self.term(call)?
        else {
            return None;
        };
        let [arg] = args.as_ref() else { return None };
        let Operand::Move(receiver) = arg.node else {
            return None;
        };
        let edge = self.branch(at)?;
        if !self.tcx.is_lang_item(adt.did(), hir::LangItem::String)
            || !self
                .tcx
                .is_lang_item(func.const_fn_def()?.0, hir::LangItem::CloneFn)
            || receiver != *temp
            || self.definitions.get(&temp.as_local()?)?.as_slice() != [at]
            || from.local != target.id.local
            || !matches!(from.projection.as_slice(), [ProjectionElem::Deref])
            || !arm.body.span.source_equal(self.mir.source_info(call).span)
            || !self.real_edge(call, returned.start_location())
            || p.arm != Some(edge)
            || at.block != edge.1.block
        {
            return None;
        }
        self.exclusive_retry(out, view, p, edge)?;
        // The limit must be the compiler-proved last direct use of
        // this same holder, at the receiver expression on this edge.
        let (current,_)=one(out.iter().enumerate().filter(|(_,q)|choose(q)
            && q.arm==Some(edge) && q.domain.witness==p.domain.witness && q.cue()==p.cue()
            && matches!(q.fact(),Fact::DirectLimit{holder,limit:ReferenceLimitKind::Current,exposed:false}
                if holder.id==target.id)))?;
        let guard = arm.guard?;
        let at_row = self.tcx.row_of(guard.span);
        let line = rows.get(&at_row.0)?.0;
        // The short failure heading must name just this one visible test.
        if self.tcx.end_row_of(guard.span) != at_row
            || line == 0
            || rows.get(&self.tcx.row_of(arm.pat.span).0)?.0 != line
            || rows.get(&self.tcx.row_of(arm.body.span).0)?.0 != line
            || !nodes.iter().any(|n| {
                n.attribute("data-rv-kind") == Some("dot")
                    && n.attribute("data-rv-line").and_then(|x| x.parse().ok()) == Some(line)
                    && n.attribute("data-rv-event")
                        .is_some_and(|v| v.split_whitespace().any(|s| s == "static_borrow"))
            })
            || arms
                .iter()
                .filter_map(|x| x.guard)
                .filter(|g| {
                    rows.get(&self.tcx.row_of(g.span).0)
                        .is_some_and(|r| r.0 == line)
                })
                .count()
                != 1
        {
            return None;
        }
        let TerminatorKind::SwitchInt { targets, .. } = self.term(edge.0)? else {
            return None;
        };
        let no = targets.target_for_value(0).start_location();
        let (failed,other)=one(out.iter().enumerate().filter(|(_,q)|choose(q)
            && q.arm==Some((edge.0,no)) && q.domain.witness==MarkWitness::Edge(edge.0,no)
            && matches!(q.fact(),Fact::DirectLimit{holder,limit:ReferenceLimitKind::Branch,exposed:false}
                if holder.id==target.id)))?;
        let Cue::All(yes) = p.cue()? else { return None };
        let Cue::All(failure) = other.cue()? else {
            return None;
        };
        let (last, prefix) = failure.split_last()?;
        if prefix != yes.split_last()?.1 {
            return None;
        }
        self.guard_range(view, guard, (edge.0, no), last, false)?;
        Some(RefRetry{borrow,current,failed,line,proof:format!(
            "; same String, disjoint guard tests, {:?} succeeds at {:?} with Clone receiver at {at:?}, or fails at {no:?} with the holder dead",edge.0,edge.1)})
    }
}
