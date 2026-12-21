//! Resolve the written input, including its position among otherwise
//! indistinguishable arguments. Follow the actual reborrow operand.
use super::*;
use rustc_hir::{ExprKind, Node};

impl<'tcx> Compiler<'_, 'tcx> {
    fn reference_input(
        &self,
        call: Location,
        slot: usize,
        outer: Location,
        maker: Location,
        nested: bool,
    ) -> Option<String> {
        let TerminatorKind::Call {
            func,
            args,
            call_source: CallSource::Normal,
            ..
        } = self.term(call)?
        else {
            return None;
        };
        let name = self.written_path(call, func.const_fn_def()?.0)?;
        let fun = self.written_function(call)?;
        let Node::Expr(app) = self.tcx.parent_hir_node(fun.hir_id) else {
            return None;
        };
        let ExprKind::Call(path, inputs) = app.kind else {
            return None;
        };
        let input = inputs.get(slot)?;
        let ExprKind::AddrOf(rustc_hir::BorrowKind::Ref, mode, mut inner) = input.kind else {
            return None;
        };
        let (_, Rvalue::Ref(_, kind, _)) = self.assignment(outer)? else {
            return None;
        };
        if nested {
            let ExprKind::AddrOf(rustc_hir::BorrowKind::Ref, Mutability::Not, value) = inner.kind
            else {
                return None;
            };
            inner = value;
        }
        let site = self.mir.source_info(call).span;
        let source = self.mir.source_info(maker).span.source_callsite();
        (fun.hir_id == path.hir_id
            && inputs.len() == args.len()
            && input.span == self.mir.source_info(outer).span
            && !input.span.from_expansion()
            && input.span == args[slot].span
            && site.contains(input.span)
            && !site.from_expansion()
            && !source.is_dummy()
            && inner.span.source_callsite() == source
            && input.span.contains(source)
            && mode.is_mut() == matches!(kind, BorrowKind::Mut { .. })
            && self.tcx.row_of(site) == self.tcx.row_of(site.shrink_to_hi()))
        .then_some(name)
    }

    // A reference may be taken to the *reference*. Neither of these
    // loans is a reborrow of the other. The compiler then reborrows
    // the second reference, which alone supplies the call operand.
    pub(super) fn temporary_argument(
        &self,
        maker: Location,
        issue: Location,
        result: Option<(Location, String)>,
    ) -> Option<Bound> {
        let (slot, Rvalue::Ref(_, kind, _)) = self.assignment(issue)? else {
            return None;
        };
        let next = issue.successor_within_block();
        let nested = matches!(self.assignment(next),Some((_,Rvalue::Ref(_,BorrowKind::Shared,p))) if p==slot);
        let outer = if nested { next } else { issue };
        if nested && (!matches!(kind, BorrowKind::Shared) || result.is_some()) {
            return None;
        }
        let (reference, _) = self.assignment(outer)?;
        let reborrow = self.follow_reborrow(outer, *reference)?;
        let (arg, Rvalue::Ref(r, how, q)) = self.assignment(reborrow)? else {
            return None;
        };
        let ty::ReVar(vid) = r.kind() else {
            return None;
        };
        let dest = self.consumer(reborrow, *arg)?;
        let TerminatorKind::Call {
            func,
            args,
            target: Some(target),
            ..
        } = self.term(dest)?
        else {
            return None;
        };
        let mut inputs = args
            .iter()
            .enumerate()
            .filter(|(_, a)| matches!(a.node,Operand::Move(p) if p==*arg));
        let (pos, _) = inputs.next()?;
        if inputs.next().is_some()
            || q.projection[..] != [ProjectionElem::Deref]
            || reference.as_local() != Some(q.local)
            || self.invocation(dest, func)
        {
            return None;
        }
        self.straight(outer, reborrow)?;
        let after = target.start_location();
        let idx = self.bwf.borrow_set.location_map().get_index_of(&reborrow);
        let active = match (kind, how, idx) {
            (BorrowKind::Shared, BorrowKind::Shared, None) => None,
            (
                BorrowKind::Mut {
                    kind: MutBorrowKind::Default,
                },
                BorrowKind::Mut {
                    kind: MutBorrowKind::TwoPhaseBorrow,
                },
                Some(_),
            ) => Some(self.tracking_end(reborrow, dest, after)?),
            _ => return None,
        };
        let range = vid.as_u32();
        let points = self.raw.regions.get(&range)?;
        if !points.contains(&loc(reborrow)) || !self.live_since(reborrow, idx, range, dest) {
            return None;
        }
        // A coercion can call Deref before the visible application.
        // If that first return keeps the loan live, prove the later
        // reborrow and call separately. Do not infer result aliasing.
        if self.tracking_end(issue, dest, after).is_none() {
            if nested
                || result.is_some()
                || !matches!(kind, BorrowKind::Shared)
                || args.len() != 1
                || pos != 0
            {
                return None;
            }
            return self.through_return(maker, issue, reborrow, dest);
        }
        let callee = self.reference_input(dest, pos, outer, maker, nested)?;
        if self.mir.source_info(outer).span != self.mir.source_info(reborrow).span
            || points.contains(&loc(after))
        {
            return None;
        }
        let loan = self.tracking_end(issue, dest, after)?;
        let mut route = vec![maker, issue];
        let (view, second) = if nested {
            if args.len() != 1
                || self.mir.source_info(issue).span.from_expansion()
                || !self
                    .mir
                    .source_info(outer)
                    .span
                    .contains(self.mir.source_info(issue).span)
            {
                return None;
            }
            route.push(outer);
            (
                View::Nested(callee),
                Some(self.tracking_end(outer, dest, after)?),
            )
        } else {
            let subject = if let Some((at, name)) = result {
                if dest != at || args.len() != 1 {
                    return None;
                }
                Subject::Result(name)
            } else {
                Subject::Temporary
            };
            let position = (args.len() > 1).then_some(pos + 1);
            (
                View::Call {
                    callee,
                    subject,
                    position,
                },
                None,
            )
        };
        route.extend([reborrow, dest, after]);
        let mut bound = Bound::new(view, loan, route);
        bound.loans.extend(second);
        bound.activation = active;
        Some(bound)
    }

    fn through_return(
        &self,
        maker: Location,
        issue: Location,
        reborrow: Location,
        via: Location,
    ) -> Option<Bound> {
        let TerminatorKind::Call {
            func,
            destination,
            target: Some(bb),
            ..
        } = self.term(via)?
        else {
            return None;
        };
        let at = self.follow_reborrow(via, *destination)?;
        let (pass, Rvalue::Ref(r, BorrowKind::Shared, _)) = self.assignment(at)? else {
            return None;
        };
        let ty::ReVar(vid) = r.kind() else {
            return None;
        };
        let call = self.consumer(at, *pass)?;
        let TerminatorKind::Call {
            args,
            target: Some(normal),
            call_source: CallSource::Normal,
            ..
        } = self.term(call)?
        else {
            return None;
        };
        let to = normal.start_location();
        if args.len() != 1
            || !matches!(args[0].node,Operand::Move(p) if p==*pass)
            || self.bwf.borrow_set.location_map().contains_key(&at)
            || !self.live_since(at, None, vid.as_u32(), call)
            || self.raw.regions.get(&vid.as_u32())?.contains(&loc(to))
            || self.straight(bb.start_location(), at).is_none()
        {
            return None;
        }
        let id = func.const_fn_def()?.0;
        let name = if self.tcx.trait_of_assoc(id) == self.tcx.lang_items().deref_trait() {
            self.reference_input(call, 0, issue, maker, false)?
        } else {
            self.reference_input(via, 0, issue, maker, false)?;
            let span = self.mir.source_info(call).span;
            if span.from_expansion()
                || !span.contains(self.mir.source_info(via).span)
                || self.tcx.row_of(span) != self.tcx.row_of(span.shrink_to_hi())
            {
                return None;
            }
            self.activation_method(at, call)?.method
        };
        Some(Bound::new(
            View::Through(name),
            self.tracking_end(issue, call, to)?,
            vec![maker, issue, reborrow, via, at, call, to],
        ))
    }
}
