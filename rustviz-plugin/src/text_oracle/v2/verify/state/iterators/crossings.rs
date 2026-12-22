//! Follow a loan through the operation that actually invalidates it.
//! These predicates select one expression or one reaching definition.
//! A separate location-sensitive replay has to reject the added use.
use super::*;

impl<'tcx> Compiler<'_, 'tcx> {
    // Only the written operator is an assignment. An ordinary addition
    // can read the very same place and .add_assign() is a method call.
    pub(super) fn written_update(&self, at: Location) -> Option<rustc_span::Span> {
        let span = self.mir.source_info(at).span;
        if span.is_dummy() || span.from_expansion() {
            return None;
        }
        let owner = self
            .tcx
            .local_def_id_to_hir_id(self.mir.source.def_id().as_local()?)
            .owner;
        only(
            self.tcx
                .hir_owner_nodes(owner)
                .nodes
                .iter()
                .filter_map(|node| {
                    let rustc_hir::Node::Expr(expr) = node.node else {
                        return None;
                    };
                    (matches!(expr.kind, rustc_hir::ExprKind::AssignOp(..))
                        && expr.span.source_equal(span)
                        && expr.span.ctxt() == span.ctxt())
                    .then_some(expr.hir_id)
                }),
        )?;
        Some(span)
    }

    // A checked compound assignment reads the old value, tests for
    // overflow, then writes the result. The first invalidation remains
    // on the read. Identify the written operation and replay the holder
    // after the store, never between steps of the source expression.
    pub(super) fn compound_write(&self, at: Location, lhs: Place<'tcx>) -> Option<Location> {
        let span = self.written_update(at)?;
        only(self.run_through(at).into_iter().filter_map(|(q, step)| {
            if step <= 0 || self.mir.source_info(q).span != span {
                return None;
            }
            let (dst, _) = self.assignment(q)?;
            (*dst == lhs).then_some(q)
        }))
    }

    // A shared borrow of *x can be reborrowed once on the way into
    // a function. A method called elsewhere on x is not the event.
    pub(super) fn shared_argument_conflict(
        &self,
        at: Location,
        borrowed: Place<'tcx>,
    ) -> Option<(Location, Location, Action, rustc_span::Span)> {
        let (ptr, Rvalue::Ref(_, BorrowKind::Shared, through)) = self.assignment(at)? else {
            return None;
        };
        if !borrowed.projection.is_empty()
            || through.local != borrowed.local
            || through.projection[..] != [ProjectionElem::Deref]
            || !self.mir.local_decls[borrowed.local].ty.is_ref()
        {
            return None;
        }
        let (again, _, true) = self.projected_use(*ptr, at)? else {
            return None;
        };
        let (input, Rvalue::Ref(_, BorrowKind::Shared, _)) = self.assignment(again)? else {
            return None;
        };
        let call = self.consumer(again, *input)?;
        let TerminatorKind::Call {
            func,
            args,
            target: Some(target),
            call_source: CallSource::Normal,
            ..
        } = self.term(call)?
        else {
            return None;
        };
        if !args.iter().any(|a| a.node.place() == Some(*input)) {
            return None;
        }
        Some((
            call,
            target.start_location(),
            Action::Call(self.callee(call, func)?),
            self.mir.source_info(call).span,
        ))
    }

    // In println!("{}", refs[0]) the shared borrow at the conflict
    // feeds Index::index. Only its result is borrowed for formatting.
    pub(super) fn printed_element_conflict(
        &self,
        at: Location,
        borrowed: Place<'tcx>,
    ) -> Option<(Location, Location, Action, rustc_span::Span)> {
        let (input, Rvalue::Ref(_, BorrowKind::Shared, src)) = self.assignment(at)? else {
            return None;
        };
        if *src != borrowed {
            return None;
        }
        let call = self.consumer(at, *input)?;
        let TerminatorKind::Call {
            func,
            args,
            destination,
            ..
        } = self.term(call)?
        else {
            return None;
        };
        if self.tcx.trait_of_assoc(func.const_fn_def()?.0)?
            != self.tcx.lang_items().index_trait()?
            || args.first()?.node.place() != Some(*input)
        {
            return None;
        }
        let (again, _, true) = self.projected_use(*destination, call)? else {
            return None;
        };
        let (_, Rvalue::Ref(_, BorrowKind::Shared, _)) = self.assignment(again)? else {
            return None;
        };
        let conflict = self.printed_input(at, borrowed, again)?;
        conflict
            .3
            .contains(self.mir.source_info(call).span.source_callsite())
            .then_some(conflict)
    }

    // When a vector starts empty, the loan enters at push, after the
    // definition of the local. Check both call arguments and the receiver.
    pub(super) fn pushed_loan(
        &self,
        local: Local,
        issue: Location,
        defs: &[Location],
        at: Location,
    ) -> Option<Location> {
        let &[def] = defs else { return None };
        let dom = self.mir.basic_blocks.dominators();
        if !def.dominates(issue, dom)
            || !issue.dominates(at, dom)
            || !self.mir.local_decls[local]
                .ty
                .ty_adt_def()
                .is_some_and(|d| self.tcx.is_diagnostic_item(rustc_span::sym::Vec, d.did()))
        {
            return None;
        }
        let loan = self.bwf.borrow_set.location_map().get(&issue)?;
        let pass = loan.assigned_place();
        let call = self.consumer(issue, pass)?;
        let TerminatorKind::Call {
            func,
            args,
            target: Some(target),
            call_source: CallSource::Normal,
            ..
        } = self.term(call)?
        else {
            return None;
        };
        let [receiver, value] = &args[..] else {
            return None;
        };
        let f = func.const_fn_def()?.0;
        if value.node.place() != Some(pass)
            || self.tcx.trait_of_assoc(f).is_some()
            || self.tcx.item_name(f).as_str() != "push"
            || !self.tcx.opt_associated_item(f)?.is_method()
            || !target.start_location().dominates(at, dom)
        {
            return None;
        }
        let arg = receiver.node.place()?;
        let &[take] = self.definitions.get(&arg.as_local()?)?.as_slice() else {
            return None;
        };
        let (saved, Rvalue::Ref(_, BorrowKind::Mut { .. }, from)) = self.assignment(take)? else {
            return None;
        };
        (*saved == arg && from.as_local() == Some(local) && self.consumer(take, arg) == Some(call))
            .then_some(call)
    }

    // A definition before a fork can still reach an operation inside
    // one arm. Do not follow an overwrite, a loop or an imaginary edge.
    pub(super) fn reaches_arm(
        &self,
        issue: Location,
        defs: &[Location],
        at: Location,
    ) -> Option<Location> {
        let def = self.assignment_reaching_call(issue, defs, at)?;
        let dom = self.mir.basic_blocks.dominators();
        if !issue.dominates(def, dom)
            || !def.dominates(at, dom)
            || self.run(issue, def).is_none()
            || defs
                .iter()
                .any(|&other| other != def && self.carries(other, at, defs))
        {
            return None;
        }
        Some(def)
    }

    // A conditional Some can be the only incoming variant carrying a
    // loan. Verify the initial None and the distinct, optional store.
    pub(super) fn maybe_stored(
        &self,
        local: Local,
        issue: Location,
        defs: &[Location],
        at: Location,
    ) -> Option<Location> {
        let dom = self.mir.basic_blocks.dominators();
        if defs.len() != 2 || issue.dominates(at, dom) {
            return None;
        }
        let def = self.assignment_reaching_call(issue, defs, at)?;
        let init = *defs.iter().find(|&&d| d != def)?;
        if !init.dominates(issue, dom)
            || !init.dominates(at, dom)
            || !self.carries(init, at, defs)
            || !issue.dominates(def, dom)
            || self.run(issue, def).is_none()
        {
            return None;
        }
        let opt = self.mir.local_decls[local].ty.ty_adt_def()?;
        if !self
            .tcx
            .is_diagnostic_item(rustc_span::sym::Option, opt.did())
        {
            return None;
        }
        let (slot, Rvalue::Aggregate(none, empty)) = self.assignment(init)? else {
            return None;
        };
        if slot.as_local() != Some(local)
            || !empty.is_empty()
            || !matches!(**none,AggregateKind::Adt(id,index,..) if id==opt.did() &&
                opt.variant(index).name.as_str()=="None")
        {
            return None;
        }
        let loan = self.bwf.borrow_set.location_map().get(&issue)?;
        let construction = self.consumer(issue, loan.assigned_place())?;
        let (value, Rvalue::Aggregate(some, args)) = self.assignment(construction)? else {
            return None;
        };
        if !matches!(**some,AggregateKind::Adt(id,index,..) if id==opt.did() &&
            opt.variant(index).name.as_str()=="Some")
            || args.len() != 1
            || args.iter().next()?.place() != Some(loan.assigned_place())
        {
            return None;
        }
        if construction != def {
            let (dst, Rvalue::Use(Operand::Move(src))) = self.assignment(def)? else {
                return None;
            };
            if dst.as_local() != Some(local)
                || src != value
                || self.consumer(construction, *value) != Some(def)
            {
                return None;
            }
        } else if value.as_local() != Some(local) {
            return None;
        }
        Some(def)
    }

    pub(super) fn distinct_holder(
        &self,
        place: &Named,
        n: roxmltree::Node<'_, '_>,
    ) -> Option<String> {
        let local = place.id.local;
        let decl = self.declaration(local)?;
        let label = crate::expr_visitor_utils::display_text(&decl.column);
        // The column can already be distinct by number alone. Check
        // the HIR spelling, the MIR binding row and the exact surface.
        let declaration = self.mir.local_decls[local].source_info.span;
        if declaration.is_dummy() || declaration.from_expansion() {
            return None;
        }
        let line = self.rows.get(&self.tcx.row_of(declaration).0)?.0;
        if !place.id.projection.is_empty()
            || n.attribute("data-rv-var")? != label
            || n.attribute("data-rv-kind")? != "line"
            || self.names.get(&local)? != &label
            || place.name != format!("{label} from L{line}")
            || !self.mir.local_decls[local]
                .ty
                .ty_adt_def()
                .is_some_and(|d| self.tcx.is_diagnostic_item(rustc_span::sym::Vec, d.did()))
        {
            return None;
        }
        Some(label)
    }
}
