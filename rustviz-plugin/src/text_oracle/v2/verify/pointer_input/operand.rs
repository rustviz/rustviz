//! Start at the actual call operand. A separate conversion can feed
//! the same operand on each incoming arm. None of the points where
//! borrows end participate in finding that operand.
use super::*;
use rustc_hir::{Expr, ExprKind, Node};
use rustc_span::Span;

pub(in super::super) struct Input<'tcx> {
    pub site: Site,
    pub expression: &'tcx Expr<'tcx>,
    pub reference: Place<'tcx>,
    pub comparison: bool,
}

// One non-duplicated use of a private pointer slot, matched to
// the resolved callee and a particular written argument.
pub(super) struct Target<'tcx> {
    pub slot: Place<'tcx>,
    pub expression: &'tcx Expr<'tcx>,
    pub comparison: bool,
    pub callee: String,
    pub label: String,
}

// The HIR expression whose value is adjusted to a raw pointer.
// Do not pick an arbitrary expression inside a block or an if.
fn values<'tcx>(e: &'tcx Expr<'tcx>) -> Option<Vec<&'tcx Expr<'tcx>>> {
    let tail = |expr: &'tcx Expr<'tcx>| match expr.kind {
        ExprKind::Block(block, None) => block.expr,
        _ => Some(expr),
    };
    match e.kind {
        ExprKind::If(_, yes, Some(no)) => Some(vec![tail(yes)?, tail(no)?]),
        _ => Some(vec![e]),
    }
}

impl<'tcx> Compiler<'_, 'tcx> {
    // For several invocations on one displayed row, use each exact
    // written application. Even identical calls have distinct source
    // starts. This is presentation, never the operand lookup.
    fn invocation_label(&self, call: Location, name: &str) -> Option<String> {
        let span = self.mir.source_info(call).span;
        let TerminatorKind::Call { func, .. } = self.term(call)? else {
            return None;
        };
        let def = func.const_fn_def()?.0;
        let sm = self.tcx.sess.source_map();
        let mut other = false;
        let mut identical = false;
        for &at in &self.uses.calls {
            if at == call {
                continue;
            }
            let Some(TerminatorKind::Call { func, .. }) = self.term(at) else {
                continue;
            };
            if func.const_fn_def().is_none_or(|(id, _)| id != def) {
                continue;
            }
            let also = self.mir.source_info(at).span;
            if self.tcx.row_of(also) != self.tcx.row_of(span) {
                continue;
            }
            if also.lo() == span.lo() {
                return None;
            }
            other = true;
            identical |= sm.span_to_snippet(also).ok()? == sm.span_to_snippet(span).ok()?;
        }
        if !other {
            return Some(name.into());
        }
        if let Some(text) = self.pointer_spelling(span).filter(|_| !identical) {
            return Some(text);
        }
        let column = sm.lookup_char_pos(span.lo()).col_display + 1;
        Some(format!("{name} at column {column}"))
    }

    pub(super) fn pointer_spelling(&self, span: Span) -> Option<String> {
        if span.is_dummy() || span.from_expansion() {
            return None;
        }
        let s = self.tcx.sess.source_map().span_to_snippet(span).ok()?;
        (s.len() <= 76
            && s.split_whitespace().count() <= 4
            && s.chars()
                .all(|c| c.is_alphanumeric() || "_ :(),&.[]*".contains(c)))
        .then_some(s)
    }

    // Addressing through an exposed reference (e.g. after swap)
    // does not expose the new argument slot. In that case examine
    // every normal successor for a touch of that slot, up to the
    // call. In particular, no escapes, storage changes or cycles.
    pub(super) fn reaches_pointer_call(
        &self,
        start: Location,
        slot: Place<'tcx>,
        call: Location,
    ) -> Option<()> {
        let local = slot.as_local()?;
        if !self.exposed.contains(&local) {
            return self.crosses_choice(start, slot, call);
        }
        if !self.independent_slot(local) {
            return None;
        }
        let uses = self.uses.touches.get(&local)?;
        let mut done = BTreeSet::from([call]);
        let mut active = BTreeSet::new();
        let mut todo = vec![(start, false)];
        while let Some((at, leaving)) = todo.pop() {
            if done.contains(&at) {
                continue;
            }
            if leaving {
                active.remove(&at);
                done.insert(at);
                continue;
            }
            if !active.insert(at)
                || at != start
                    && (uses.contains(&at)
                        || self.mir[at.block]
                            .statements
                            .get(at.statement_index)
                            .is_some_and(
                                |s| matches!(s.kind, StatementKind::StorageLive(l) if l==local),
                            ))
            {
                return None;
            }
            todo.push((at, true));
            let n = todo.len();
            todo.extend(
                self.next
                    .get(&at)?
                    .iter()
                    .copied()
                    .filter(|&next| self.real_edge(at, next))
                    .map(|next| (next, false)),
            );
            if todo.len() == n {
                return None;
            }
        }
        Some(())
    }

    pub(super) fn pointer_target(
        &self,
        call: Location,
        i: usize,
        md: &MoveData<'tcx>,
    ) -> Option<Target<'tcx>> {
        let TerminatorKind::Call {
            func,
            args,
            call_source: CallSource::Normal,
            ..
        } = self.term(call)?
        else {
            return None;
        };
        let Operand::Move(slot) = args[i].node else {
            return None;
        };
        let local = slot.as_local()?;
        let ty = self.mir.local_decls[local].ty;
        if !matches!(ty.kind(), ty::RawPtr(..) | ty::FnPtr(..)) {
            return None;
        }
        let (def, _) = func.const_fn_def()?;
        let comparison = self
            .tcx
            .is_diagnostic_item(rustc_span::Symbol::intern("ptr_eq"), def);
        // Also allow a single copied raw argument to a non-local
        // function. This case can only prove a typed pointer result.
        let copied=ty.is_raw_ptr() && args.len()==1 && self.definitions.get(&local).is_some_and(|v|
            matches!(v.as_slice(),[at] if matches!(self.assignment(*at),Some((_,Rvalue::Use(Operand::Copy(_)))))));
        if !(comparison && args.len() == 2
            || (def.is_local() || copied)
                && matches!(self.tcx.def_kind(def), rustc_hir::def::DefKind::Fn))
            || local.index() <= self.mir.arg_count
            || self.mir.local_decls[local].is_user_variable()
            || self.raw.mir.names.contains_key(&local.as_u32())
            || args
                .iter()
                .filter(|a| a.node.place().is_some_and(|q| q.local == local))
                .count()
                != 1
            || md.loc_map[call]
                .iter()
                .filter(|&&k| md.move_paths[md.moves[k].path].place == slot)
                .count()
                != 1
        {
            return None;
        }
        let span = self.mir.source_info(call).span;
        if span.is_dummy()
            || span.from_expansion()
            || self.tcx.row_of(span) != self.tcx.row_of(span.shrink_to_hi())
        {
            return None;
        }
        let path = self.written_function(call)?;
        let Node::Expr(application) = self.tcx.parent_hir_node(path.hir_id) else {
            return None;
        };
        let ExprKind::Call(fun, written) = application.kind else {
            return None;
        };
        if fun.hir_id != path.hir_id
            || written.len() != args.len()
            || !application.span.source_equal(span)
            || !span.contains(args[i].span)
            || args[i].span.from_expansion()
            || !written[i].span.source_equal(args[i].span)
        {
            return None;
        }
        let callee = self.written_path(call, def)?;
        let label = self.invocation_label(call, &callee)?;
        Some(Target {
            slot,
            expression: &written[i],
            comparison,
            callee,
            label,
        })
    }

    fn pointer_operand(
        &self,
        call: Location,
        i: usize,
        md: &MoveData<'tcx>,
    ) -> Option<Vec<Input<'tcx>>> {
        let Target {
            slot,
            expression,
            comparison,
            callee,
            label,
        } = self.pointer_target(call, i, md)?;
        let local = slot.local;
        let ty = self.mir.local_decls[local].ty;
        let ty::RawPtr(pointee, mutable) = *ty.kind() else {
            return None;
        };
        let values = values(expression)?;
        let defs = self.definitions.get(&local)?;
        if defs.len() != values.len() || !self.prefix_from(call, |at| defs.contains(&at)) {
            return None;
        }
        let mut matched = BTreeSet::new();
        let mut inputs = vec![];
        for &at in defs {
            let (dest, Rvalue::RawPtr(kind, source)) = self.assignment(at)? else {
                return None;
            };
            if *dest != slot || !self.reachable.contains(&at) {
                return None;
            }
            let address = self.mir.source_info(at).span;
            let mut options = values
                .iter()
                .copied()
                .filter(|e| e.span.source_equal(address));
            let expr = options.next()?;
            if options.next().is_some()
                || address.from_expansion()
                || expr.span.from_expansion()
                || !matched.insert(address.lo())
            {
                return None;
            }
            let (base, ProjectionElem::Deref) = source.iter_projections().last()? else {
                return None;
            };
            let reference = Place {
                local: base.local,
                projection: self.tcx.mk_place_elems(base.projection),
            };
            let ty::Ref(_, referent, by) = *reference.ty(self.mir, self.tcx).ty.kind() else {
                return None;
            };
            let erased = |t| self.tcx.erase_and_anonymize_regions(t);
            let typeck = self.tcx.typeck(expr.hir_id.owner.def_id);
            if !matches!(
                (kind, mutable),
                (RawPtrKind::Const, Mutability::Not) | (RawPtrKind::Mut, Mutability::Mut)
            ) || by != mutable
                || erased(referent) != erased(pointee)
                || erased(typeck.expr_ty_adjusted_opt(expr)?) != erased(ty)
            {
                return None;
            }
            self.reaches_pointer_call(at, slot, call)?;
            let site = Site {
                address: at,
                after: at.successor_within_block(),
                call,
                passed: PlaceId::local(local),
                source: PlaceId::new(self.tcx, reference),
                argument: i + 1,
                callee: callee.clone(),
                spelling: (label != callee).then(|| label.clone()),
                alternatives: defs.iter().copied().filter(|&q| q != at).collect(),
            };
            inputs.push(Input {
                site,
                expression: expr,
                reference,
                comparison,
            });
        }
        Some(inputs)
    }

    pub(in super::super) fn raw_arguments(
        &self,
        md: &MoveData<'tcx>,
    ) -> BTreeMap<Location, Input<'tcx>> {
        let mut found = BTreeMap::new();
        for &call in &self.uses.calls {
            let Some(TerminatorKind::Call { args, .. }) = self.term(call) else {
                continue;
            };
            if !self.reachable.contains(&call) {
                continue;
            }
            for i in 0..args.len() {
                if let Some(inputs) = self.pointer_operand(call, i, md) {
                    for input in inputs {
                        found.insert(input.site.address, input);
                    }
                }
            }
        }
        // Keep the established wording if the named operand and
        // position already distinguish the invocation on this row.
        let compact = found
            .iter()
            .filter_map(|(&at, input)| {
                if input.site.spelling.is_none()
                    || !input.comparison
                    || input.reference.as_local().is_none()
                {
                    return None;
                }
                let name = self.named(input.reference)?;
                self.named_position(input, &name, &found).then_some(at)
            })
            .collect::<Vec<_>>();
        for address in compact {
            if let Some(operand) = found.get_mut(&address) {
                operand.site.spelling = None;
            }
        }
        found
    }
    // A named source can itself distinguish two calls on a row. For
    // example the first pointer can come from result in one invocation
    // and same in the other. In this case the name and ordinal alone
    // identify the call. Require a plain, verified and differently named
    // operand in that very position of *every* other comparison.
    fn named_position(
        &self,
        own: &Input<'tcx>,
        holder: &Named,
        inputs: &BTreeMap<Location, Input<'tcx>>,
    ) -> bool {
        let exact = |v: &Input<'tcx>, h: &Named| {
            v.comparison
                && v.reference.as_local().is_some()
                && v.site.alternatives.is_empty()
                && matches!(v.expression.kind, rustc_hir::ExprKind::Path(..))
                && self.pointer_spelling(v.expression.span).as_ref() == Some(&h.name)
        };
        if own.site.spelling.is_none() || !exact(own, holder) {
            return false;
        }
        let row = self.tcx.row_of(self.mir.source_info(own.site.call).span);
        let mut seen = false;
        for &call in &self.uses.calls {
            if call == own.site.call || self.tcx.row_of(self.mir.source_info(call).span) != row {
                continue;
            }
            let Some(TerminatorKind::Call { func, .. }) = self.term(call) else {
                continue;
            };
            let Some((def, _)) = func.const_fn_def() else {
                continue;
            };
            if !self
                .tcx
                .is_diagnostic_item(rustc_span::Symbol::intern("ptr_eq"), def)
            {
                continue;
            }
            let mut options = inputs
                .values()
                .filter(|v| v.site.call == call && v.site.argument == own.site.argument);
            let Some(other) = options.next() else {
                return false;
            };
            let Some(name) = self.named(other.reference) else {
                return false;
            };
            if options.next().is_some()
                || !exact(other, &name)
                || name.name == holder.name
                || name.id == holder.id
            {
                return false;
            }
            seen = true;
        }
        seen
    }
}
