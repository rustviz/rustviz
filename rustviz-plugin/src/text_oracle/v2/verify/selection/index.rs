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
