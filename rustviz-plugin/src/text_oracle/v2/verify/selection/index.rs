//! The index in a built-in projection is a local, not its value.
//! Resolve the input to that local at the access itself. In particular,
//! the two loans in a[i].len() + a[j].len() need independent proofs.
use super::*;

impl<'tcx> Compiler<'_, 'tcx> {
    // Use the binding itself, never a prediction of its numeric value.
    // Both a mutable binding and a second binding with the same name
    // could change the meaning of the subscript by the end of a loan.
    fn index_binding(&self, src: Place<'tcx>, read: Location) -> Option<String> {
        let local = src.as_local()?;
        let decl = &self.mir.local_decls[local];
        if !matches!(decl.ty.kind(), ty::Uint(ty::UintTy::Usize))
            || decl.mutability.is_mut()
            || self.shadowed.contains(&local)
            || self.exposed.contains(&local)
        {
            return None;
        }
        match self
            .definitions
            .get(&local)
            .map(Vec::as_slice)
            .unwrap_or_default()
        {
            [] if self.mir.args_iter().any(|arg| arg == local) => {}
            [def]
                if decl.is_user_variable()
                    && *def != read
                    && def.dominates(read, self.mir.basic_blocks.dominators()) => {}
            _ => return None,
        }
        self.names.get(&local).cloned()
    }

    fn index_local(&self, index: Local, at: Location) -> Option<String> {
        let slot = Place::from(index);
        let def = self.prior(slot, at)?;
        let (dst, Rvalue::Use(input)) = self.assignment(def)? else {
            return None;
        };
        if *dst != slot {
            return None;
        }
        self.index_value(input, def)
    }

    fn index_value(&self, input: &Operand<'tcx>, read: Location) -> Option<String> {
        if !matches!(
            input.ty(self.mir, self.tcx).kind(),
            ty::Uint(ty::UintTy::Usize)
        ) {
            return None;
        }
        match input {
            Operand::Constant(c) => Some(
                c.const_
                    .try_eval_target_usize(self.tcx, self.mir.typing_env(self.tcx))?
                    .to_string(),
            ),
            Operand::Copy(src) => self.index_binding(*src, read),
            _ => None,
        }
    }

    // IndexMut accepts the literal itself or a scratch local holding
    // the result of evaluating the index expression.
    pub(super) fn index_operand(&self, input: &Operand<'tcx>, at: Location) -> Option<String> {
        self.index_value(input, at)
            .or_else(|| self.index_local(input.place()?.as_local()?, at))
    }

    // A spelling from HIR is only a label. Check the operand of the
    // actual Index call before attaching it to a borrow and its end.
    // Range syntax lowers to a lang-item value, with a separate
    // operand for each bound. A bound may itself be staged in MIR.
    pub(super) fn index_key(&self, input: &Operand<'tcx>, at: Location) -> Option<String> {
        use rustc_hir::LangItem;
        if let Some(key) = self.index_operand(input, at) {
            return Some(key);
        }
        let ty = input.ty(self.mir, self.tcx);
        let id = ty.ty_adt_def()?.did();
        if matches!(input, Operand::Constant(_)) && self.tcx.is_lang_item(id, LangItem::RangeFull) {
            return Some("..".into());
        }
        let range = [
            LangItem::RangeFull,
            LangItem::RangeFrom,
            LangItem::RangeTo,
            LangItem::Range,
        ]
        .into_iter()
        .find(|&item| self.tcx.is_lang_item(id, item))?;
        let slot = input.place()?;
        let make = self.prior(slot, at)?;
        let (dst, Rvalue::Aggregate(_, bounds)) = self.assignment(make)? else {
            return None;
        };
        if *dst != slot {
            return None;
        }
        let value = |bound| self.index_operand(bound, make);
        match (range, bounds.raw.as_slice()) {
            (LangItem::RangeFull, []) => Some("..".into()),
            (LangItem::RangeFrom, [start]) => Some(format!("{}..", value(start)?)),
            (LangItem::RangeTo, [end]) => Some(format!("..{}", value(end)?)),
            (LangItem::Range, [start, end]) => Some(format!("{}..{}", value(start)?, value(end)?)),
            _ => None,
        }
    }

    pub(super) fn indexed_expression(&self, s: &Selection) -> Option<String> {
        let TerminatorKind::Call {
            call_source: CallSource::OverloadedOperator,
            args,
            ..
        } = self.term(s.call)?
        else {
            return None;
        };
        if s.operation != ProjectionCall::Index {
            return None;
        }
        let (_, Rvalue::Ref(_, _, src)) = self.assignment(s.issue)? else {
            return None;
        };
        for elem in src.projection {
            if let ProjectionElem::Index(index) = elem {
                self.index_local(index, s.issue)?;
            }
        }
        let [base, key] = args.as_ref() else {
            return None;
        };
        self.index_key(&key.node, s.call)?;
        if let Some(code) = self.operator_expression(s.call) {
            return Some(code);
        }
        // A line break between the base and the brackets can prevent
        // quoting the complete expression. Only reconstruct a simple
        // binding whose written receiver is the MIR root. Use the
        // value of this call's second operand, never a neighbouring
        // token, for its subscript.
        let span = self.mir.source_info(s.call).span;
        if [span, base.span, key.span]
            .iter()
            .any(|s| s.is_dummy() || s.from_expansion())
            || !matches!(src.projection.as_slice(), [] | [ProjectionElem::Deref])
            || self.shadowed.contains(&src.local)
        {
            return None;
        }
        let name = self.names.get(&src.local)?;
        if self.tcx.sess.source_map().span_to_snippet(base.span).ok()? != *name {
            return None;
        }
        let index = self.index_operand(&key.node, s.call)?;
        let code = format!("{name}[{index}]");
        (code.len() <= 48).then_some(code)
    }

    fn indexed_method(&self, at: Location) -> Option<(Place<'tcx>, rustc_hir::def_id::DefId)> {
        let (slot, Rvalue::Ref(_, BorrowKind::Shared | BorrowKind::Mut { .. }, p)) =
            self.assignment(at)?
        else {
            return None;
        };
        if !self.reachable.contains(&at)
            || !p
                .projection
                .iter()
                .any(|e| matches!(e, ProjectionElem::Index(_)))
        {
            return None;
        }
        let call = self.consumer(at, *slot)?;
        let TerminatorKind::Call { args, func, .. } = self.term(call)? else {
            return None;
        };
        let id = func.const_fn_def()?.0;
        (args.first()?.node.place() == Some(*slot) && self.tcx.opt_associated_item(id)?.is_method())
            .then_some((*p, id))
    }

    // Keep the ordinary description for a lone receiver. When the same
    // method is called through this collection again, disambiguate the
    // receivers wherever their names appear, including their loan ends.
    // The other call establishes only the need for a subscript. The
    // subscript itself comes solely from this Ref and its reaching def.
    pub(in super::super) fn receiver_index(&self, p: Place<'tcx>, index: Local) -> Option<String> {
        let touches = self.uses.touches.get(&p.local)?;
        let mut issues = touches.iter().copied().filter(|&at| {
            matches!(self.assignment(at), Some((_, Rvalue::Ref(_, BorrowKind::Shared | BorrowKind::Mut { .. }, q))) if *q == p)
        });
        let at = issues.next()?;
        if issues.next().is_some() {
            return None;
        }
        let (_, method) = self.indexed_method(at)?;
        if !touches.iter().any(|&other| {
            other != at
                && self
                    .indexed_method(other)
                    .is_some_and(|(q, id)| q.local == p.local && method == id)
        }) {
            return None;
        }
        self.index_local(index, at)
    }
}
