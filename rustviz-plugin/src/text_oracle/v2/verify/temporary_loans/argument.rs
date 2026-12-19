//! Explicit references to unnamed results passed to a function.
//! A reborrow handed to the callee may outlive that call.
use super::*;

impl Compiler<'_, '_> {
    // An address in a later argument can have the same type, producer
    // and end edge. Resolve the actual HIR argument of this MIR call,
    // including the address operator and the expression it borrows.
    fn written_temporary_input(
        &self,
        call: Location,
        position: usize,
        issue: Location,
        producer: Location,
    ) -> Option<()> {
        use rustc_hir::{ExprKind, Node};
        let TerminatorKind::Call { args, func, .. } = self.term(call)? else {
            return None;
        };
        let fun = self.written_function(call)?;
        let Node::Expr(application) = self.tcx.parent_hir_node(fun.hir_id) else {
            return None;
        };
        let ExprKind::Call(callee, values) = application.kind else {
            return None;
        };
        let input = values.get(position)?;
        let ExprKind::AddrOf(rustc_hir::BorrowKind::Ref, mode, value) = input.kind else {
            return None;
        };
        let owner = self.mir.source.def_id().as_local()?;
        let ty::FnDef(def, _) = *self.tcx.typeck(owner).expr_ty(fun).kind() else {
            return None;
        };
        let data = self.bwf.borrow_set.location_map().get(&issue)?;
        (def == func.const_fn_def()?.0
            && callee.hir_id == fun.hir_id
            && values.len() == args.len()
            && input.span == self.mir.source_info(issue).span
            && value.span == self.mir.source_info(producer).span
            && mode.is_mut() == matches!(data.kind(), BorrowKind::Mut { .. }))
        .then_some(())
    }

    pub(super) fn argument_limit(&self, p: &Proven) -> Option<Interval> {
        let (dest, producer, start) = match p.fact() {
            Fact::Result {
                dest,
                via: ResultPath::Temporary,
                callee: maker,
            } => {
                let MarkWitness::Edge(producer, start) = p.domain.witness else {
                    return None;
                };
                let (value, name, after) = self.temporary_result(producer, dest.id.local)?;
                if value != *dest || dest.ty != Category::Value || name != *maker || start != after
                {
                    return None;
                }
                (dest, producer, start)
            }
            _ => {
                let (dest, at) = self.aggregate_receipt(p)?;
                (dest, at, at)
            }
        };
        let (k, issue) = self.temporary_issue(dest.id.local)?;
        let loans = self.bwf.borrow_set.location_map();
        let bd = loans.get(&issue)?;
        self.straight(start, issue)?;
        let first = bd.assigned_place();
        let reborrow = self.follow_reborrow(issue, first)?;
        let (arg, Rvalue::Ref(r, kind, q)) = self.assignment(reborrow)? else {
            return None;
        };
        let ty::ReVar(vid) = r.kind() else {
            return None;
        };
        let region = vid.as_u32();
        let call = self.consumer(reborrow, *arg)?;
        let TerminatorKind::Call {
            func,
            args,
            target: Some(next),
            call_source: CallSource::Normal,
            ..
        } = self.term(call)?
        else {
            return None;
        };
        let mut inputs = args
            .iter()
            .enumerate()
            .filter(|(_, input)| matches!(input.node, Operand::Move(x) if x == *arg));
        let (position, input) = inputs.next()?;
        if inputs.next().is_some() {
            return None;
        }
        if args.len() > 1 || matches!(p.fact(), Fact::Store { .. }) {
            self.written_temporary_input(call, position, issue, producer)?;
        }
        let full = self.mir.source_info(call).span;
        let parent = self.mir.source_info(issue).span;
        let source = self.mir.source_info(producer).span;
        if self.invocation(call, func)
            || full.from_expansion()
            || parent.from_expansion()
            || input.span != parent
            || self.mir.source_info(reborrow).span != parent
            || !full.contains(parent)
            || !parent.contains(source)
            || parent.lo() >= source.lo()
            || self.tcx.row_of(full) != self.tcx.row_of(full.shrink_to_hi())
        {
            return None;
        }
        let callee = self.callee(call, func)?;
        let index = loans.get_index_of(&reborrow);
        let kind = match (bd.kind(), kind, index) {
            (BorrowKind::Shared, BorrowKind::Shared, None) => LoanKind::Shared,
            (
                BorrowKind::Mut {
                    kind: MutBorrowKind::Default,
                },
                BorrowKind::Mut {
                    kind: MutBorrowKind::TwoPhaseBorrow,
                },
                Some(idx),
            ) => {
                let b = loans.get(&reborrow)?;
                if !self.raw.issued.contains(&(idx as u32, loc(reborrow)))
                    || b.borrowed_place() != *q
                    || b.assigned_place() != *arg
                    || b.activation_location() != TwoPhaseActivation::ActivatedAt(call)
                {
                    return None;
                }
                LoanKind::Mutable
            }
            _ => return None,
        };
        let loan = Loan {
            source: dest.clone(),
            region: bd.region().as_u32(),
            kind,
            issue: format!("{issue:?}"),
            index: Some(k),
            receiver: None,
            reborrow_through: None,
            needs_mut: None,
            via: None,
        };
        let points = self.raw.regions.get(&region)?;
        let both = |from, to| {
            self.ends(issue, &loan, from, to)
                && self.live_since(reborrow, index, region, from)
                && !points.contains(&loc(to))
        };
        let normal = next.start_location();
        let (from, to, assertion) = if both(call, normal) {
            (call, normal, None)
        } else {
            // Only the normal exit of the enclosing assertion. The
            // comparison's own return is too early for these loans.
            let mut at = normal;
            for _ in 0..self.next.len() {
                let [to] = self.next.get(&at)?.as_slice() else {
                    break;
                };
                if self.prev.get(to)?.as_slice() != [at] {
                    return None;
                }
                at = *to;
            }
            let span = self.mir.source_info(at).span.source_callsite();
            if !span.contains(full) || self.tcx.row_of(span) != self.tcx.row_of(full) {
                return None;
            }
            let mut legs = self.next.get(&at)?.iter().filter_map(|&to| {
                let Cue::AssertSuccess { mac, .. } = self.assertion_success(at, to)? else {
                    return None;
                };
                both(at, to).then_some((at, to, Some(mac)))
            });
            let answer = legs.next()?;
            if legs.next().is_some() {
                return None;
            }
            answer
        };
        let limit = Limit::Argument {
            producer,
            reborrow,
            region,
            index,
            call,
            argument: position + 1,
            callee,
            assertion,
        };
        Some(Interval {
            issue,
            loan,
            from,
            to,
            limit,
        })
    }

    pub(super) fn check_argument_limit(&self, p: &Proven, h: &Interval) -> Option<()> {
        let Limit::Argument {
            producer,
            reborrow,
            region,
            index,
            call,
            argument,
            callee,
            assertion,
        } = &h.limit
        else {
            return None;
        };
        let (dest, produced, start) = match p.fact() {
            Fact::Result {
                dest,
                via: ResultPath::Temporary,
                callee: maker,
            } => {
                let TerminatorKind::Call {
                    func: factory,
                    destination,
                    target: Some(start),
                    ..
                } = self.term(*producer)?
                else {
                    return None;
                };
                if p.domain.witness != MarkWitness::Edge(*producer, start.start_location())
                    || self.callee(*producer, factory)?.as_str() != maker
                {
                    return None;
                }
                (dest, *destination, start.start_location())
            }
            _ => {
                let (dest, at) = self.aggregate_receipt(p)?;
                if at != *producer {
                    return None;
                }
                (dest, self.assignment(at)?.0, at)
            }
        };
        let (ptr, Rvalue::Ref(r, one, source)) = self.assignment(h.issue)? else {
            return None;
        };
        let (arg, Rvalue::Ref(s, two, q)) = self.assignment(*reborrow)? else {
            return None;
        };
        let (ty::ReVar(first), ty::ReVar(second)) = (r.kind(), s.kind()) else {
            return None;
        };
        let TerminatorKind::Call {
            func,
            args,
            target: Some(next),
            call_source: CallSource::Normal,
            ..
        } = self.term(*call)?
        else {
            return None;
        };
        let position = argument.checked_sub(1)?;
        let input = args.get(position)?;
        if args.len() > 1 || matches!(p.fact(), Fact::Store { .. }) {
            self.written_temporary_input(*call, position, h.issue, *producer)?;
            // Trace this particular operand backwards, independently of
            // the forward search for the reborrow's first consumer.
            if self.prior(input.node.place()?, *call)? != *reborrow
                || self.run(*reborrow, *call).is_none()
            {
                return None;
            }
        }
        let given = self.mir.source_info(h.issue).span;
        let value = self.mir.source_info(*producer).span;
        let full = self.mir.source_info(*call).span;
        let data = self.bwf.borrow_set.location_map();
        let issue = data.get(&h.issue)?;
        if dest != &h.loan.source
            || *source != produced
            || issue.borrowed_place() != *source
            || issue.activation_location() != TwoPhaseActivation::NotTwoPhase
            || source.as_local() != Some(dest.id.local)
            || first.as_u32() != h.loan.region
            || *one != issue.kind()
            || issue.assigned_place() != *ptr
            || ptr.as_local() != Some(q.local)
            || q.projection.as_slice() != [ProjectionElem::Deref]
            || self.definitions.get(&q.local)?.as_slice() != [h.issue]
            || self.straight(start, h.issue).is_none()
            || self.straight(h.issue, *reborrow).is_none()
            || self.consumer(*reborrow, *arg) != Some(*call)
            || !matches!(input.node,Operand::Move(x) if x==*arg)
            || self.callee(*call, func)?.as_str() != callee
            || self.invocation(*call, func)
            || full.from_expansion()
            || given.from_expansion()
            || self.tcx.row_of(full) != self.tcx.row_of(full.shrink_to_hi())
            || second.as_u32() != *region
            || !full.contains(given)
            || !given.contains(value)
            || given.lo() >= value.lo()
            || given != input.span
            || given != self.mir.source_info(*reborrow).span
            || data.get_index_of(reborrow) != *index
        {
            return None;
        }
        match (h.loan.kind, index) {
            (LoanKind::Mutable, Some(idx)) => {
                let b = data.get(reborrow)?;
                if !matches!(
                    two,
                    BorrowKind::Mut {
                        kind: MutBorrowKind::TwoPhaseBorrow
                    }
                ) || !self.raw.issued.contains(&(*idx as u32, loc(*reborrow)))
                    || b.kind() != *two
                    || b.region().as_u32() != *region
                    || b.borrowed_place() != *q
                    || b.assigned_place() != *arg
                    || b.activation_location() != TwoPhaseActivation::ActivatedAt(*call)
                {
                    return None;
                }
            }
            (LoanKind::Shared, None) => {
                let (point, vid, id, k) = self.uses.refs.get(&format!("{reborrow:?}"))?;
                if *point != *reborrow
                    || vid != region
                    || *id != PlaceId::new(self.tcx, *q)
                    || *k != LoanKind::Shared
                    || *two != BorrowKind::Shared
                {
                    return None;
                }
            }
            _ => return None,
        }
        let points = self.raw.regions.get(region)?;
        if !points.contains(&loc(h.from)) || points.contains(&loc(h.to)) {
            return None;
        }
        match assertion {
            None => (*call == h.from && h.to == next.start_location()).then_some(()),
            Some(name) => {
                let Cue::AssertSuccess { mac, .. } = self.assertion_success(h.from, h.to)? else {
                    return None;
                };
                let span = self.mir.source_info(h.from).span.source_callsite();
                (mac == *name
                    && span.contains(full)
                    && self.straight(next.start_location(), h.from).is_some())
                .then_some(())
            }
        }
    }
}
