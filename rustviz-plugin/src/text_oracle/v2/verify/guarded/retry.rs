//! Two successive guards may inspect the same field. The first failure
//! admits both success and failure of the next test. Only that test's
//! successful move can be headed by the later comparison.
mod reference;
use super::*;

impl Compiler<'_, '_> {
    // guarded_transfers has identified the actual guard view, payload
    // assignment, end of the loan and true edge through to the move.
    pub(super) fn retry_take(
        &self,
        out: &[Proven],
        view: &Proven,
        end: &Proven,
        edge: (Location, Location),
        at: Location,
    ) -> Option<usize> {
        let Fact::Borrow { loan, .. } = view.fact() else {
            return None;
        };
        let (i, take) = one(out.iter().enumerate().filter(|(_, q)| {
            q.node == view.node
                && q.arm == Some(edge)
                && q.domain.witness == MarkWitness::Point(Cut::At(at))
                && matches!(q.fact(),Fact::PartTaken { part, place, temporary: false, .. }
                    if part.id == loan.source.id && place.id == PlaceId::local(part.id.local))
        }))?;
        if take.execution.pass_heading.is_some()
            || take.execution.terminal_pass
            || end.arm != Some(edge)
            || end.cue() != take.cue()
        {
            return None;
        }
        self.exclusive_retry(out, view, take, edge)?;
        Some(i)
    }

    // Compare the two tests on the exact same payload. For a ref
    // pattern each arm has its own holder and its own guard reference.
    fn exclusive_retry(
        &self,
        out: &[Proven],
        view: &Proven,
        take: &Proven,
        edge: (Location, Location),
    ) -> Option<()> {
        use crate::facts::EndProjection::{Downcast, Field};
        let part = self.guard_payload(view)?;
        let reference = matches!(take.fact(), Fact::Borrow { .. });
        let which = view.execution.guard_attempt?;
        let hir::Node::Expr(expr) = self.tcx.hir_node(which.branch) else {
            return None;
        };
        let ExprKind::Match(_, arms, hir::MatchSource::Normal) = expr.kind else {
            return None;
        };
        let prior = arms.get(which.index.checked_sub(1)?)?;
        let guard = arms.get(which.index)?.guard?;
        let earlier = one(out.iter().filter(|p| {
            let Some(arm) = p.execution.guard_attempt else { return false };
            arm.branch == which.branch && arm.index + 1 == which.index
                && matches!(p.fact(), Fact::Borrow { loan, usage: Some(BorrowUse::Guard { .. }), .. }
                   if (reference || loan.source.id == part) && self.guard_payload(p).as_ref() == Some(&part))
        }))?;
        let Cue::All(terms) = take.cue()? else {
            return None;
        };
        let Cue::All(prefix) = view.cue()? else {
            return None;
        };
        let [(
            _,
            _,
            Cue::Enum {
                choice: Choice::Next(_),
                ..
            },
        ), (
            _,
            _,
            Cue::Enum {
                source,
                choice: Choice::Variant(_),
                ..
            },
        ), first, last] = terms.as_slice()
        else {
            return None;
        };
        if prefix != &terms[..3]
            || !source.contains(&part)
            || !matches!(
                &part.projection[source.projection.len()..],
                [Downcast(_), Field(_)]
            )
            || (!reference && !source.projection.is_empty())
        {
            return None;
        }
        let (split, got) = self.branch(earlier.arm?.0)?;
        if terms[0].0 != format!("{split:?}")
            || terms[0].1 != format!("{got:?}")
            || self.single_item_iteration((split, got)).is_some()
        {
            return None;
        }
        let rejected = view.arm?;
        let a = self.guard_range(earlier, prior.guard?, rejected, first, false)?;
        let b = self.guard_range(view, guard, edge, last, true)?;
        // If ranges overlap, the earlier guard could have taken this
        // value even though the later expression would also be true.
        (a.1 < b.0 || b.1 < a.0).then_some(())
    }

    // Resolve both reads of String::len through the actual guard
    // references. No inference from a binding's spelling or line.
    fn guard_range(
        &self,
        view: &Proven,
        guard: &hir::Expr<'_>,
        (switch, leg): (Location, Location),
        (a, z, cue): &(String, String, Cue),
        success: bool,
    ) -> Option<(u64, u64)> {
        let Cue::Comparison {
            written: Some(test),
            definition,
            value,
            slice: None,
            ..
        } = cue
        else {
            return None;
        };
        let Fact::Borrow {
            usage: Some(BorrowUse::Guard { slot, .. }),
            loan,
            ..
        } = view.fact()
        else {
            return None;
        };
        let MarkWitness::Point(Cut::At(start)) = view.domain.witness else {
            return None;
        };
        let TerminatorKind::SwitchInt {
            targets,
            discr: Operand::Move(out),
        } = self.term(switch)?
        else {
            return None;
        };
        if *value != success
            || *a != format!("{switch:?}")
            || *z != format!("{leg:?}")
            || !self.real_edge(switch, leg)
            || targets.target_for_value(u128::from(success)) != leg.block
            || targets.target_for_value(u128::from(!success)) == leg.block
            || guard.span.from_expansion()
            || self
                .tcx
                .sess
                .source_map()
                .span_to_snippet(guard.span)
                .ok()?
                .trim()
                != test
        {
            return None;
        }
        let &[def] = self.definitions.get(&out.as_local()?)?.as_slice() else {
            return None;
        };
        let (_, Rvalue::BinaryOp(op, pair)) = self.assignment(def)? else {
            return None;
        };
        let (Operand::Move(length), Operand::Constant(bound)) = &**pair else {
            return None;
        };
        if *definition != format!("{def:?}")
            || !guard.span.source_equal(self.mir.source_info(def).span)
            || def.block != switch.block
            || !def.dominates(switch, self.mir.basic_blocks.dominators())
        {
            return None;
        }
        let call = self.mir.terminator_loc(start.block);
        let TerminatorKind::Call {
            func,
            args,
            destination,
            target: Some(target),
            ..
        } = self.term(call)?
        else {
            return None;
        };
        let [arg] = args.as_ref() else { return None };
        let Operand::Move(reference) = arg.node else {
            return None;
        };
        let &[borrow] = self.definitions.get(&reference.as_local()?)?.as_slice() else {
            return None;
        };
        let (_, Rvalue::Ref(_, BorrowKind::Shared, through)) = self.assignment(borrow)? else {
            return None;
        };
        let ty::Adt(adt, ..) = through.ty(self.mir, self.tcx).ty.kind() else {
            return None;
        };
        let id = func.const_fn_def()?.0;
        if destination != length
            || *target != def.block
            || !self.real_edge(call, target.start_location())
            || through.local != slot.local
            || !match through.projection.as_slice() {
                [ProjectionElem::Deref] => loan.source.ty == Category::Value,
                [ProjectionElem::Deref, ProjectionElem::Deref] => {
                    loan.source.ty == Category::SharedRef
                }
                _ => false,
            }
            || !self.tcx.is_lang_item(adt.did(), hir::LangItem::String)
            || self.tcx.trait_of_assoc(id).is_some()
            || self.tcx.impl_of_assoc(id).is_none()
            || self.tcx.item_name(id).as_str() != "len"
            || !guard.span.contains(self.mir.source_info(call).span)
        {
            return None;
        }
        let n = bound
            .const_
            .try_eval_target_usize(self.tcx, self.mir.typing_env(self.tcx))?;
        match op {
            BinOp::Lt => Some((0, n.checked_sub(1)?)),
            BinOp::Le => Some((0, n)),
            BinOp::Gt => Some((n.checked_add(1)?, u64::MAX)),
            BinOp::Ge => Some((n, u64::MAX)),
            BinOp::Eq => Some((n, n)),
            _ => None,
        }
    }
}
