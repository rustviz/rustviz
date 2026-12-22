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

    pub(super) fn index_local(&self, index: Local, at: Location) -> Option<String> {
        let slot = Place::from(index);
        if index.index() <= self.mir.arg_count
            || self.names.contains_key(&index)
            || self.mir.local_decls[index].is_user_variable()
        {
            return self.index_binding(slot, at);
        }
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

    // At a binding, we can still state that it reborrows the result of
    // this Index call. A counter can change between iterations or even
    // before the binding comes into scope. Never give its name or value
    // to the place printer.
    pub(super) fn counter_copy(
        &self,
        input: &Operand<'tcx>,
        span: rustc_span::Span,
        call: Location,
    ) -> Option<()> {
        let Operand::Move(slot) = input else {
            return None;
        };
        let copy = self.prior(*slot, call)?;
        let (dst, Rvalue::Use(Operand::Copy(source))) = self.assignment(copy)? else {
            return None;
        };
        let local = source.as_local()?;
        let decl = &self.mir.local_decls[local];
        (*dst == *slot
            && self.consumer(copy, *slot) == Some(call)
            && self.mir.source_info(copy).span.source_equal(span)
            && !span.from_expansion()
            && matches!(decl.ty.kind(), ty::Uint(ty::UintTy::Usize))
            && decl.mutability.is_mut()
            && self.names.contains_key(&local)
            && !self.shadowed.contains(&local)
            && !self.exposed.contains(&local))
        .then_some(())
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
        if let Some(call) = self.slice_call(at) {
            return Some((call.array, call.method));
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
        // A slice method has an intervening unsizing cast. Its
        // conversion sentence needs the precise array even when the
        // method occurs just once.
        if self.slice_call(at).is_some() {
            return self.index_local(index, at);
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

// The written receiver can itself contain another indexing operation.
// Follow the exact reference passed as the first argument back to the
// previous result. A same-line or same-name call is insufficient.
impl<'tcx> Compiler<'_, 'tcx> {
    fn operator_base(&self, at: Location) -> Option<(Location, Place<'tcx>)> {
        let TerminatorKind::Call { args, .. } = self.term(at)? else {
            return None;
        };
        let ptr = args.first()?.node.place()?;
        let issue = self.prior_value(ptr, at, true)?;
        let (dst, Rvalue::Ref(_, _, base)) = self.assignment(issue)? else {
            return None;
        };
        (ptr == *dst && self.consumer(issue, ptr) == Some(at)).then_some((issue, *base))
    }

    // A built-in index is a projection in the receiver's Ref. The
    // temporary whose reaching assignment evaluates this very HIR
    // operand is the only possible source of its key. There can be
    // several array indices on the way to the next trait call.
    fn array_operand(&self, at: Location, key: rustc_span::Span) -> Option<(Location, Local)> {
        let (issue, base) = self.operator_base(at)?;
        let mut matches = base.iter_projections().filter_map(|(parent, elem)| {
            let ProjectionElem::Index(i) = elem else {
                return None;
            };
            let ty = parent.ty(self.mir, self.tcx).ty;
            if !(ty.is_array() || ty.is_slice()) {
                return None;
            }
            let def = self.prior(Place::from(i), issue)?;
            let span = self.mir.source_info(def).span;
            (!span.from_expansion() && span.source_equal(key)).then_some(i)
        });
        let index = matches.next()?;
        matches.next().is_none().then_some((issue, index))
    }

    fn previous_index(&self, at: Location) -> Option<Location> {
        let (issue, base) = self.operator_base(at)?;
        if !matches!(base.projection.first(), Some(ProjectionElem::Deref)) {
            return None;
        }
        let call = self.prior_value(Place::from(base.local), issue, true)?;
        let TerminatorKind::Call {
            destination,
            call_source: CallSource::OverloadedOperator,
            ..
        } = self.term(call)?
        else {
            return None;
        };
        (destination.as_local() == Some(base.local)).then_some(call)
    }

    fn key_at_brackets(
        &self,
        call: Location,
        brackets: rustc_span::Span,
        span: rustc_span::Span,
    ) -> Option<String> {
        let TerminatorKind::Call {
            args,
            func,
            call_source: CallSource::OverloadedOperator,
            ..
        } = self.term(call)?
        else {
            return None;
        };
        let [_, key] = args.as_ref() else { return None };
        let tr = self.tcx.trait_of_assoc(func.const_fn_def()?.0)?;
        let lang = self.tcx.lang_items();
        if ![lang.index_trait(), lang.index_mut_trait()].contains(&Some(tr))
            || !self.mir.source_info(call).span.source_equal(brackets)
            || !span.source_equal(key.span)
        {
            return None;
        }
        self.index_key(&key.node, call)
    }

    // HIR supplies punctuation and the boundaries of the written
    // operands. Every displayed key comes from its own MIR argument.
    // Keep the indexing explanation when a key cannot be named.
    pub(super) fn operator_label(
        &self,
        at: Location,
        index: bool,
        whole: &rustc_hir::Expr<'_>,
    ) -> Option<String> {
        use rustc_hir::{
            intravisit::{self, Visitor},
            Expr, ExprKind,
        };
        use rustc_span::Span;
        struct Keys(Vec<(Span, Span)>);
        impl<'h> Visitor<'h> for Keys {
            fn visit_expr(&mut self, e: &'h Expr<'h>) {
                if let ExprKind::Index(base, key, brackets) = e.kind {
                    // Replace the entire key, including any expressions
                    // inside it. Only visit indices in the receiver.
                    self.0.push((brackets, key.span));
                    self.visit_expr(base);
                } else {
                    intravisit::walk_expr(self, e);
                }
            }
        }
        let mut code = self
            .tcx
            .sess
            .source_map()
            .span_to_snippet(whole.span)
            .ok()?;
        if code.len() > 48
            || !code
                .chars()
                .all(|c| c.is_alphanumeric() || "_.[]()*".contains(c))
        {
            return None;
        }
        let mut keys = Keys(vec![]);
        keys.visit_expr(whole);
        let mut site = Some(at);
        let mut limit = code.len();
        for (i, (brackets, span)) in keys.0.into_iter().enumerate() {
            if !whole.span.contains(span) || span.is_empty() || brackets.from_expansion() {
                return None;
            }
            let low = (span.lo() - whole.span.lo()).0 as usize;
            let high = (span.hi() - whole.span.lo()).0 as usize;
            if high > limit || !code.is_char_boundary(low) || !code.is_char_boundary(high) {
                return None;
            }
            let earlier = i > 0 || !index;
            let array = site
                .filter(|_| earlier)
                .and_then(|call| self.array_operand(call, span));
            let spelling = if let Some((issue, local)) = array {
                self.index_local(local, issue)
            } else {
                if earlier {
                    site = site.and_then(|call| self.previous_index(call));
                }
                site.and_then(|call| self.key_at_brackets(call, brackets, span))
            };
            code.replace_range(low..high, spelling.as_deref().unwrap_or("…"));
            limit = low;
        }
        (code.len() <= 48).then_some(code)
    }
}

impl<'tcx> Compiler<'_, 'tcx> {
    // A function glyph on a copy arrow belongs to that operand. Two
    // calls on a line can have the same trait, hash, and even source
    // local. Resolve the actual read and its consumer before supplying
    // the candidate call to the usual operator-expression verifier.
    pub(in super::super) fn index_glyph_input(
        &self,
        node: roxmltree::Node<'_, '_>,
        at: Location,
    ) -> Option<()> {
        use crate::facts::effects::{BodyId, EffectId, EffectKind, EffectSlot};
        use crate::facts::draw_model::sites::effect_token;
        use crate::facts::Occurrence;
        use crate::svg_generator::svg_frontend::timeline_panel::single::contract::MarkHandle;
        let MarkHandle::Arrow { body, to, .. } =
            MarkHandle::parse(node.attribute("data-rv-mark")?)?
        else {
            return None;
        };
        let def = self.mir.source.def_id();
        let TerminatorKind::Call {
            func,
            args,
            target: Some(next),
            ..
        } = self.term(at)?
        else {
            return None;
        };
        if body != def.index.as_u32()
            || Some(to.as_str()) != node.attribute("data-rv-to")
            || self.callee(at, func)? != to
        {
            return None;
        }
        let effects = node.attribute("data-rv-effect")?;
        let token = |at, successor, slot| {
            effect_token(&EffectId {
                body: BodyId::new(def, String::new()),
                occurrence: Occurrence {
                    at,
                    successor,
                    exit: None,
                },
                slot,
                role: EffectKind::Copy,
            })
        };
        // A projected place and its staged operand can have distinct
        // arrows. Match either effect of this copy, and require both
        // to agree when the arrow carries both.
        let read = |op: &Operand<'tcx>, site: Location, edge: Option<String>| {
            let (copy, src) = self.glyph_copy(op, site)?;
            let source = token(copy, None, EffectSlot::Place(PlaceId::new(self.tcx, src)));
            let mut copies = effects
                .split_whitespace()
                .filter(|s| s.starts_with("Copy@"))
                .peekable();
            copies.peek()?;
            copies
                .all(|s| s == source || Some(s) == edge.as_deref())
                .then_some(())
        };
        for (slot, arg) in args.iter().enumerate() {
            let edge = token(at, Some(next.start_location()), EffectSlot::Operand(slot));
            if read(&arg.node, at, Some(edge)).is_some() {
                return Some(());
            }
        }
        // For s[..n] the copied n goes into a range, not directly
        // into Index. Require the bound, aggregate and call in order.
        let [_, key] = args.as_ref() else { return None };
        let Operand::Move(slot) = key.node else {
            return None;
        };
        let make = self.prior(slot, at)?;
        let (dst, Rvalue::Aggregate(_, bounds)) = self.assignment(make)? else {
            return None;
        };
        if *dst != slot || self.consumer(make, slot) != Some(at) {
            return None;
        }
        let mut matched = bounds.iter().filter(|op| read(op, make, None).is_some());
        matched.next()?;
        matched.next().is_none().then_some(())
    }

    fn glyph_copy(&self, input: &Operand<'tcx>, at: Location) -> Option<(Location, Place<'tcx>)> {
        match input {
            Operand::Copy(src) => Some((at, *src)),
            Operand::Move(slot) => {
                let copy = self.prior(*slot, at)?;
                let (dest, Rvalue::Use(Operand::Copy(src))) = self.assignment(copy)? else {
                    return None;
                };
                (*dest == *slot && self.consumer(copy, *slot) == Some(at)).then_some((copy, *src))
            }
            _ => None,
        }
    }
}
