//! A move into an unnamed slot can precede either a final move or
//! a destruction. Use the *existing* branch and drop proofs. In
//! particular, do not treat a Drop terminator on empty storage as an
//! operation or treat preparing the first argument as passing it.
use super::*;

impl<'tcx> Compiler<'_, 'tcx> {
    fn staged_string(
        &self,
        md: &MoveData<'tcx>,
        read: Location,
        slot: Place<'tcx>,
    ) -> Option<Named> {
        let (target, Rvalue::Use(op)) = self.assignment(read)? else {
            return None;
        };
        let input = self.moved_member(md, read, op)?;
        let source = self.named(input)?;
        if *target != slot
            || input.as_local().is_none()
            || source.id != PlaceId::new(self.tcx, input)
            || self.mir.source_info(read).span.from_expansion()
            || self.string_origin(slot.ty(self.mir, self.tcx).ty).is_none()
            || self.question_slots.contains(&input.local)
        {
            return None;
        }
        Some(source)
    }

    pub(super) fn single_repeat(
        &self,
        md: &MoveData<'tcx>,
        p: &Proven,
    ) -> Option<(Detail, String)> {
        let Fact::Store {
            dest,
            stored: None,
            iterator: false,
            ..
        } = p.fact()
        else {
            return None;
        };
        let MarkWitness::Point(Cut::At(at)) = p.domain.witness else {
            return None;
        };
        let (out, Rvalue::Repeat(op, count)) = self.assignment(at)? else {
            return None;
        };
        let ty::Array(_, len) = out.ty(self.mir, self.tcx).ty.kind() else {
            return None;
        };
        if len.try_to_target_usize(self.tcx) != Some(1)
            || count.try_to_target_usize(self.tcx) != Some(1)
            || self.mir.source_info(at).span.from_expansion()
            || out.as_local().is_none()
            || self.named(*out)?.id != dest.id
            || !self.reachable.contains(&at)
        {
            return None;
        }
        let (slot, read) = self.prior_member(md, at, op)?;
        let from = self.staged_string(md, read, slot)?;
        self.run(read, at)?;
        Some((
            Detail::Single {
                from: from.name,
                array: dest.name.clone(),
            },
            format!(
                "{read:?} {slot:?} = move {:?}, {at:?} {out:?} = [move {slot:?}; 1]",
                from.id
            ),
        ))
    }

    // Zero-length repetition lowers to a move and a retained drop,
    // *then* an empty array aggregate. Require the same written repeat
    // in HIR, the exact input expression and the normal Drop target.
    fn zero_repeat(&self, read: Location, drop: Location, slot: Place<'tcx>) -> Option<Location> {
        use rustc_hir::{
            intravisit::{self, Visitor},
            Expr, ExprKind,
        };
        struct Repeat {
            span: rustc_span::Span,
            input: rustc_span::Span,
            count: usize,
        }
        impl<'tcx> Visitor<'tcx> for Repeat {
            fn visit_expr(&mut self, e: &'tcx Expr<'tcx>) {
                if let ExprKind::Repeat(input, _) = e.kind {
                    if e.span.source_equal(self.span) && input.span.source_equal(self.input) {
                        self.count += 1;
                    }
                }
                intravisit::walk_expr(self, e);
            }
        }
        let TerminatorKind::Drop { target, .. } = self.term(drop)? else {
            return None;
        };
        let build = target.start_location();
        let (out, Rvalue::Aggregate(kind, items)) = self.assignment(build)? else {
            return None;
        };
        let AggregateKind::Array(element) = **kind else {
            return None;
        };
        let ty::Array(_, len) = out.ty(self.mir, self.tcx).ty.kind() else {
            return None;
        };
        let span = self.mir.source_info(drop).span;
        let input = self.mir.source_info(read).span;
        if !items.is_empty()
            || len.try_to_target_usize(self.tcx) != Some(0)
            || element != slot.ty(self.mir, self.tcx).ty
            || span.is_dummy()
            || span.from_expansion()
            || !span.source_equal(self.mir.source_info(build).span)
            || !span.contains(input)
            || self.run(drop, build) != Some(1)
            || self.run(read, drop).is_none()
        {
            return None;
        }
        let mut r = Repeat {
            span,
            input,
            count: 0,
        };
        r.visit_expr(
            self.tcx
                .hir_maybe_body_owned_by(self.mir.source.def_id().as_local()?)?
                .value,
        );
        (r.count == 1).then_some(build)
    }

    pub(super) fn dropped_input(
        &self,
        md: &MoveData<'tcx>,
        drop: Location,
        slot: Place<'tcx>,
    ) -> Option<(Detail, String)> {
        let read = self.prior(slot, drop)?;
        let source = self.staged_string(md, read, slot)?;
        let evidence = format!(
            "{read:?} {slot:?} = move {:?}, retained drop({slot:?}) at {drop:?}",
            source.id
        );
        if let Some(build) = self.zero_repeat(read, drop, slot) {
            return Some((
                Detail::Empty { from: source.name },
                format!("{evidence}, empty repeat at {build:?}"),
            ));
        }
        let (split, leg) = self.branch(drop)?;
        let Cue::Enum {
            source: control,
            choice: Choice::Residual,
            ..
        } = self.cue(split, leg)?
        else {
            return None;
        };
        let &[branch] = self.definitions.get(&control.local)?.as_slice() else {
            return None;
        };
        self.run(read, branch)?;
        self.run(leg, drop)?;
        let (_, path) = self.through_question(md, read, slot, branch)?;
        Some((
            Detail::Abandoned { from: source.name },
            format!("{evidence}, residual {split:?} -> {leg:?}, {path}"),
        ))
    }

    pub(super) fn prepared_input(
        &self,
        md: &MoveData<'tcx>,
        p: &Proven,
    ) -> Option<(Detail, String)> {
        let Fact::Consumed {
            source,
            recipient: None,
            macro_name: None,
            replaced: false,
            ..
        } = p.fact()
        else {
            return None;
        };
        if p.execution.consumed_call.is_some()
            || p.execution.consumed_place.is_some()
            || p.execution.called.is_some()
            || p.execution.assignment_order.is_some()
        {
            return None;
        }
        let &[read] = p.route() else { return None };
        let branch = self.mir.terminator_loc(read.block);
        let TerminatorKind::Call { func, .. } = self.term(branch)? else {
            return None;
        };
        if !self
            .tcx
            .is_lang_item(func.const_fn_def()?.0, rustc_hir::LangItem::TryTraitBranch)
        {
            return None;
        }
        let (slot, _) = self.assignment(read)?;
        if self.staged_string(md, read, *slot)?.id != source.id {
            return None;
        }
        self.through_question(md, read, *slot, branch)
    }

    // Success must consume this exact slot as a single, named argument.
    // The result must in turn be an owned input of a constructor. A
    // further fork (for instance another ?) would need another condition.
    fn through_question(
        &self,
        md: &MoveData<'tcx>,
        read: Location,
        slot: Place<'tcx>,
        branch: Location,
    ) -> Option<(Detail, String)> {
        use rustc_hir::{ByRef, LangItem, PatKind};
        let TerminatorKind::Call {
            func,
            args,
            destination: control,
            target: Some(normal),
            ..
        } = self.term(branch)?
        else {
            return None;
        };
        let [operand] = &args[..] else { return None };
        if !self
            .tcx
            .is_lang_item(func.const_fn_def()?.0, LangItem::TryTraitBranch)
            || !self.real_edge(branch, normal.start_location())
            || !self
                .mir
                .source_info(branch)
                .span
                .is_desugaring(rustc_span::DesugaringKind::QuestionMark)
        {
            return None;
        }
        let input = operand.node.place()?;
        let test = self.prior(input, branch)?;
        let (value, Rvalue::Use(op)) = self.assignment(test)? else {
            return None;
        };
        let name = self.named(op.place()?)?.name;
        let site = self.mir.source_info(branch).span.source_callsite();
        let question = self.tcx.sess.source_map().span_to_snippet(site).ok()?;
        if *value != input
            || self.run(read, test)? == 0
            || site.from_expansion()
            || question != format!("{name}?")
        {
            return None;
        }
        let split = self.mir.terminator_loc(*normal);
        let mut success = self.next.get(&split)?.iter().copied().filter(|&leg| {
            matches!(self.cue(split,leg),Some(Cue::Enum{source,choice:Choice::Continue,..})
                if source==PlaceId::new(self.tcx,*control))
        });
        let leg = success.next()?;
        if success.next().is_some() {
            return None;
        }
        // A non-Copy success payload can introduce a Drop terminator
        // before the actual call. Cross it only when the immediately
        // preceding instruction moved out that *whole* local into
        // another argument of this very call. Its storage is empty.
        let mut call = self.mir.terminator_loc(leg.block);
        let mut extracted = None;
        if let Some(TerminatorKind::Drop {
            place,
            target,
            replace: false,
            ..
        }) = self.term(call)
        {
            let handoff = Location {
                statement_index: call.statement_index.checked_sub(1)?,
                ..call
            };
            let (other, Rvalue::Use(op)) = self.assignment(handoff)? else {
                return None;
            };
            if place.as_local().is_none()
                || place == other
                || *place == slot
                || self.moved_member(md, handoff, op)? != *place
                || !self.real_edge(call, target.start_location())
            {
                return None;
            }
            call = self.mir.terminator_loc(*target);
            if self.consumer(handoff, *other) != Some(call)
                || self.prior(*other, call) != Some(handoff)
            {
                return None;
            }
            extracted = Some(*other);
        }
        let TerminatorKind::Call {
            func,
            args,
            destination,
            target: Some(ret),
            call_source: CallSource::Normal,
            ..
        } = self.term(call)?
        else {
            return None;
        };
        if !self.real_edge(call, ret.start_location())
            || self.mir.source_info(call).span.from_expansion()
            || self.run(leg, call).is_none()
            || self.branch(call) != Some((split, leg))
            || extracted.is_some_and(|other| {
                !args
                    .iter()
                    .any(|a| self.moved_member(md, call, &a.node) == Some(other))
            })
            || self.prior(slot, call) != Some(read)
            || self.invocation(call, func)
        {
            return None;
        }
        let mut incoming = args
            .iter()
            .enumerate()
            .filter(|(_, a)| a.node.place() == Some(slot));
        let (index, arg) = incoming.next()?;
        if incoming.next().is_some() || self.moved_member(md, call, &arg.node)? != slot {
            return None;
        }
        let (id, _) = func.const_fn_def()?;
        let body = self.tcx.hir_maybe_body_owned_by(id.as_local()?)?;
        if body.params.len() != args.len() {
            return None;
        }
        let PatKind::Binding(mode, _, ident, None) = body.params.get(index)?.pat.kind else {
            return None;
        };
        if !matches!(mode.0, ByRef::No) || ident.span.from_expansion() || ident.span.is_dummy() {
            return None;
        }
        let parameter = self
            .tcx
            .sess
            .source_map()
            .span_to_snippet(ident.span)
            .ok()?;
        if parameter.strip_prefix("r#").unwrap_or(&parameter) != ident.name.as_str() {
            return None;
        }
        let build = self.consumer(call, *destination)?;
        let (_, Rvalue::Aggregate(kind, ops)) = self.assignment(build)? else {
            return None;
        };
        let (i, op) = ops
            .iter()
            .enumerate()
            .find(|(_, op)| op.place() == Some(*destination))?;
        let part = self.component(kind, i, ops.len())?;
        if self.prior_member(md, build, op)? != (*destination, call)
            || self.run(call, build).is_none()
        {
            return None;
        }
        Some((
            Detail::Prepared {
                question,
                parameter,
                callee: self.callee(call, func)?,
            },
            format!(
                "{read:?} -> {slot:?} before {test:?} and {branch:?}, Continue \
                 {split:?} -> {leg:?}, extracted second input {extracted:?}, {call:?} \
                 operand {index} moves {slot:?}, {build:?} {part:?} receives \
                 {destination:?}"
            ),
        ))
    }
}
