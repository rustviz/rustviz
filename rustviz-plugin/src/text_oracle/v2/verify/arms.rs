//! Short arm labels come from a switch and its actual discriminant.
//! The label never decides which edge will execute and is never used
//! as a guard for some other fact.
use super::*;

impl<'tcx> Compiler<'_, 'tcx> {
    // Two tests on a tuple of borrowed enums may both select None.
    // Distinguish the inputs only when we can walk the exact field
    // back to a named source without any intervening replacement.
    fn tuple_test(&self, p: Place<'tcx>, mut at: Location, variant: &str) -> Option<Choice> {
        let [ProjectionElem::Field(field, _), ProjectionElem::Deref] = &p.projection[..] else {
            return None;
        };
        let &[pack] = self.definitions.get(&p.local)?.as_slice() else {
            return None;
        };
        if self.mir.local_decls[p.local].is_user_variable() || self.exposed.contains(&p.local) {
            return None;
        }
        let (_, Rvalue::Aggregate(kind, ops)) = self.assignment(pack)? else {
            return None;
        };
        if !matches!(**kind, AggregateKind::Tuple) {
            return None;
        }
        let tmp = ops.iter().nth(field.index())?.place()?;
        let &[borrow] = self.definitions.get(&tmp.as_local()?)?.as_slice() else {
            return None;
        };
        let (_, Rvalue::Ref(_, BorrowKind::Shared, source)) = self.assignment(borrow)? else {
            return None;
        };
        if self.consumer(borrow, tmp) != Some(pack) || source.as_local().is_none() {
            return None;
        }
        let input = self.named(*source)?;
        for _ in 0..=self.next.len() {
            let mut previous = self
                .prev
                .get(&at)?
                .iter()
                .copied()
                .filter(|&x| self.real_edge(x, at));
            let prev = previous.next()?;
            if previous.next().is_some() {
                return None;
            }
            if prev == pack {
                return Some(Choice::Tuple {
                    variant: variant.into(),
                    input,
                    borrow: format!("{borrow:?}"),
                    pack: format!("{pack:?}"),
                    field: field.index(),
                    arity: ops.len(),
                    first: None,
                });
            }
            if let Some(stmt) = self.mir[prev.block].statements.get(prev.statement_index) {
                match &stmt.kind {
                    StatementKind::Assign(a)
                        if a.0.as_local().is_some_and(|l| l != p.local)
                            && matches!(a.1, Rvalue::Discriminant(_)) => {}
                    StatementKind::StorageLive(l) | StatementKind::StorageDead(l)
                        if *l != p.local => {}
                    StatementKind::PlaceMention(_) | StatementKind::FakeRead(_) => {}
                    _ => return None,
                }
            } else if !matches!(
                self.term(prev),
                Some(
                    TerminatorKind::SwitchInt { .. }
                        | TerminatorKind::FalseEdge { .. }
                        | TerminatorKind::Goto { .. }
                )
            ) {
                return None;
            }
            at = prev;
        }
        None
    }

    // Label a scalar comparison, never evaluate it. Only a direct,
    // unmodified binding and a representable integer literal can
    // supply a short condition. The fallback names the outcome.
    fn condition(
        &self,
        at: Location,
        outcome: bool,
        op: BinOp,
        left: &Operand<'_>,
        right: &Operand<'_>,
    ) -> Option<(Named, &'static str, String)> {
        let n = right.constant()?;
        if !n.const_.ty().is_integral() {
            return None;
        }
        let bits = n.const_.try_to_scalar_int()?;
        let value = bits.to_bits_unchecked();
        if value > 127 {
            return None;
        }
        let local = left.place()?.as_local()?;
        let x = if let Some(x) = self.named(Place::from(local)) {
            x
        } else {
            let &[def] = self.definitions.get(&local)?.as_slice() else {
                return None;
            };
            let (_, Rvalue::Use(Operand::Copy(q))) = self.assignment(def)? else {
                return None;
            };
            if self.straight(def, at)? != 1 || self.exposed.contains(&local) {
                return None;
            }
            self.named(Place::from(q.as_local()?))?
        };
        // Negate only total comparisons on primitive integers.
        let symbol = match (op, outcome) {
            (BinOp::Eq, true) | (BinOp::Ne, false) => "==",
            (BinOp::Eq, false) | (BinOp::Ne, true) => "!=",
            (BinOp::Lt, true) | (BinOp::Ge, false) => "<",
            (BinOp::Lt, false) | (BinOp::Ge, true) => ">=",
            (BinOp::Gt, true) | (BinOp::Le, false) => ">",
            (BinOp::Gt, false) | (BinOp::Le, true) => "<=",
            _ => return None,
        };
        Some((x, symbol, value.to_string()))
    }

    pub(super) fn cue(&self, split: Location, leg: Location) -> Option<Cue> {
        let mut cue = self.single_cue(split, leg)?;
        // For a nested test of the second element, keep the first
        // selected variant as well. Both decisions must refer to the
        // exact same two-element tuple.
        if let Cue::Enum {
            choice:
                Choice::Tuple {
                    field: 1,
                    arity: 2,
                    pack,
                    first,
                    ..
                },
            ..
        } = &mut cue
        {
            if let Some((s, t)) = self.branch(split) {
                if let Some(Cue::Enum {
                    choice:
                        Choice::Tuple {
                            field: 0,
                            pack: prior,
                            variant,
                            ..
                        },
                    ..
                }) = self.single_cue(s, t)
                {
                    if prior == *pack {
                        *first = Some((variant, format!("{s:?}"), format!("{t:?}")))
                    }
                }
            }
        }
        Some(cue)
    }

    // A call can change a struct through &mut before an if. Escape
    // analysis propagates that history to copies of its integer field
    // and even to the Boolean. Identify the fresh test result itself.
    // This does not license substitution of the field at any later use.
    fn fresh_field_test(&self, split: Location, def: Location, result: Local, value: bool) -> Option<Cue> {
        if def.block != split.block || def.statement_index + 1 != split.statement_index
            || self.mir.local_kind(result) != rustc_middle::mir::LocalKind::Temp
            || !self.independent_slot(result) || self.names.contains_key(&result) {
            return None;
        }
        let (dst,Rvalue::BinaryOp(op,operands)) = self.assignment(def)? else {return None};
        if dst.as_local() != Some(result)
            || !matches!(op, BinOp::Gt|BinOp::Ge|BinOp::Lt|BinOp::Le|BinOp::Eq|BinOp::Ne) {
            return None;
        }
        let input = operands.0.place()?.as_local()?;
        let &[copy] = self.definitions.get(&input)?.as_slice() else {return None};
        let (scratch, Rvalue::Use(Operand::Copy(field))) = self.assignment(copy)? else {return None};
        let ty = field.ty(self.mir, self.tcx).ty;
        if copy.block != def.block || copy.statement_index + 1 != def.statement_index
            || scratch.as_local() != Some(input) || !self.independent_slot(input)
            || self.mir.local_kind(input) != rustc_middle::mir::LocalKind::Temp
            || !ty.is_integral() || operands.1.constant()?.const_.ty() != ty
            || !matches!(&field.projection[..], [ProjectionElem::Field(..)])
            || !self.exposed.contains(&field.local) {
            return None;
        }
        let source = self.named(*field)?;
        let span = self.mir.source_info(copy).span;
        if span.from_expansion() || !self.mir.source_info(def).span.contains(span)
            || self.tcx.sess.source_map().span_to_snippet(span).ok()? != source.name {
            return None;
        }
        Some(Cue::Comparison {
            written: Some(self.written_comparison(def)?),
            slice: None, definition: format!("{def:?}"), value, condition: None,
        })
    }

    // This branch tests a single source field through a shared reference.
    // Require the copy itself, immediately followed by the switch on the
    // copy. In particular, a transformed or negated test cannot use it.
    fn reference_field_test(
        &self,
        split: Location,
        def: Location,
        local: Local,
        value: bool,
    ) -> Option<Cue> {
        if split.block != def.block || split.statement_index != def.statement_index + 1
            || self.mir.local_kind(local) != rustc_middle::mir::LocalKind::Temp
            || !self.independent_slot(local) {
            return None;
        }
        let (dst, Rvalue::Use(Operand::Copy(src))) = self.assignment(def)? else { return None };
        let ty::Ref(_, base, mutability) = self.mir.local_decls[src.local].ty.kind() else { return None };
        if dst.as_local() != Some(local) || mutability.is_mut()
            || !self.names.contains_key(&src.local)
            || !base.ty_adt_def()?.is_struct()
            || !matches!(&src.projection[..], [ProjectionElem::Deref, ProjectionElem::Field(..)])
            || !src.ty(self.mir, self.tcx).ty.is_bool() {
            return None;
        }
        let tested = self.named(*src)?;
        let span = self.mir.source_info(def).span;
        if span.from_expansion() || !span.source_equal(self.mir.source_info(split).span)
            || self.tcx.sess.source_map().span_to_snippet(span).ok()? != tested.name {
            return None;
        }
        Some(Cue::Boolean { tested, value })
    }

    pub(super) fn single_cue(&self, split: Location, leg: Location) -> Option<Cue> {
        let TerminatorKind::SwitchInt { discr, targets } = self.term(split)? else {
            return None;
        };
        if !self.real_edge(split, leg) {
            return None;
        }
        let local = discr.place()?.as_local()?;
        let target = |x| targets.target_for_value(x).start_location() == leg;
        if self.mir.local_decls[local].ty.is_bool() && target(0) != target(1) {
            if let Some(cue) = self.passing_assertion(split, leg) {
                return Some(cue);
            }
            // The failure edge is a separate boundary for outer loans.
            // Name the actual assertion, never an anonymous comparison.
            if let Some(Cue::AssertSuccess{mac,..})=self.next[&split].iter().find(|&&x|x!=leg)
                .and_then(|other|self.passing_assertion(split,*other)) {
                return Some(Cue::AssertFailure{mac:mac.to_owned()})
            }
            // A compiler temporary is not a source condition. A raw
            // true/false label can be actively misleading for an
            // inverted test. Only a direct named boolean qualifies.
            let at_split = self.named(Place::from(local));
            let tested = if let Some(name) = at_split {
                name
            } else {
                let &[def] = self.definitions.get(&local)?.as_slice() else {
                    return None;
                };
                if let Some(cue) = self.reference_field_test(split, def, local, target(1)) {
                    return Some(cue);
                }
                if self.exposed.contains(&local) {
                    return self.fresh_field_test(split, def, local, target(1));
                }
                let distance = self.straight(def, split)?;
                if distance != 1 {
                    // A guard block can retire its operands after the
                    // comparison. Only describe the Boolean result,
                    // never the current value of a retired binding.
                    if distance == 0
                        || def.block != split.block
                        || !self.mir[split.block].statements
                            [def.statement_index + 1..split.statement_index]
                            .iter()
                            .all(|s| matches!(s.kind,StatementKind::StorageDead(l) if l!=local))
                    {
                        return None;
                    }
                }
                let comparison = |condition| {
                    Some(Cue::Comparison {
                        written:self.written_comparison(def),
                        slice: self.slice_length(def).map(|(size,_)|size),
                        definition: format!("{def:?}"),
                        value: target(1),
                        condition,
                    })
                };
                if let Some(TerminatorKind::Call {
                    func, destination, ..
                }) = self.term(def)
                {
                    let (id, _) = func.const_fn_def()?;
                    let tr = self.tcx.trait_of_assoc(id)?;
                    if destination.as_local() == Some(local)
                        && [
                            self.tcx.lang_items().eq_trait(),
                            self.tcx.lang_items().partial_ord_trait(),
                        ]
                        .contains(&Some(tr))
                    {
                        return comparison(None);
                    }
                    return None;
                }
                if let Some((_, Rvalue::BinaryOp(op, pair))) = self.assignment(def) {
                    if matches!(
                        op,
                        BinOp::Eq | BinOp::Ne | BinOp::Gt | BinOp::Ge | BinOp::Lt | BinOp::Le
                    ) {
                        return comparison(if distance == 1 {
                            self.condition(def, target(1), *op, &pair.0, &pair.1)
                        } else {
                            None
                        });
                    }
                }
                if distance == 1
                    && matches!(self.assignment(def), Some((slot,Rvalue::Use(Operand::Constant(c)))) if slot.as_local()==Some(local) && c.const_.ty().is_bool())
                    && !self.mir.source_info(def).span.from_expansion()
                    && !self.mir.source_info(split).span.from_expansion()
                {
                    // Name the test result without evaluating the literal.
                    return Some(Cue::LiteralTest {
                        definition: format!("{def:?}"),
                        value: target(1),
                    });
                }
                let (_, Rvalue::Use(Operand::Copy(p))) = self.assignment(def)? else {
                    return None;
                };
                if self.straight(def, split)? != 1 || !p.ty(self.mir, self.tcx).ty.is_bool() {
                    return None;
                }
                if p.as_local().is_none() {
                    // The closure's receiver does not have the name of
                    // the captured Boolean. Only a complete field with
                    // its own source binding can identify this test.
                    let (depth, _, field, ..) = self.environment(*p)?;
                    let caps = self.tcx.closure_captures(self.mir.source.def_id().as_local()?);
                    let span = self.mir.source_info(def).span;
                    if depth != p.projection.len() || !caps.get(field)?.place.projections.is_empty()
                        || span.from_expansion() || span.is_dummy()
                        || !span.source_equal(self.mir.source_info(split).span)
                    { return None }
                }
                self.named(*p)?
            };
            return Some(Cue::Boolean {
                tested,
                value: target(1),
            });
        }
        let def = self
            .definitions
            .get(&local)
            .and_then(|v| match v.as_slice() {
                [d] => Some(*d),
                _ => None,
            });
        // Never read a numeric discriminant as a source-level arm.
        if self.mir.local_decls[local].ty.is_integral()
            && !self.mir[split.block]
                .terminator()
                .source_info
                .span
                .from_expansion()
            && self
                .definitions
                .get(&local)
                .into_iter()
                .flatten()
                .all(|&d| !matches!(self.assignment(d), Some((_, Rvalue::Discriminant(_)))))
        {
            let otherwise = targets.otherwise() == leg.block;
            let mut choices = targets.iter().filter(|&(_, t)| otherwise || t == leg.block);
            let (n, bb) = choices.next()?;
            if n > 127 || choices.next().is_some() || otherwise && bb == leg.block {
                return None;
            }
            return Some(Cue::Pattern {
                tested: self.named(Place::from(local)),
                local: local.as_u32(),
                number: n.to_string(),
                otherwise,
            });
        }
        let def = def?;
        let (_, Rvalue::Discriminant(p)) = self.assignment(def)? else {
            return None;
        };
        self.straight(def, split)?;
        if self.exposed.contains(&local) {
            return None;
        }
        let ty::Adt(adt, _) = p.ty(self.mir, self.tcx).ty.kind() else {
            return None;
        };
        if !adt.is_enum() {
            return None;
        }
        let mut selected = adt.discriminants(self.tcx).filter(|(_, d)| target(d.val));
        let (index, d) = selected.next()?;
        if selected.next().is_some() {
            return None;
        }
        let v = adt.variant(index);
        let source = PlaceId::new(self.tcx, *p);
        let choice=if self.tcx.is_lang_item(v.def_id,rustc_hir::LangItem::ControlFlowContinue)
            || self.tcx.is_lang_item(v.def_id,rustc_hir::LangItem::ControlFlowBreak) {
            let &[call]=self.definitions.get(&p.as_local()?)?.as_slice() else{return None};
            let TerminatorKind::Call{func,..}=self.term(call)? else{return None};
            let (id,_)=func.const_fn_def()?;
            if !self.tcx.is_lang_item(id,rustc_hir::LangItem::TryTraitBranch)
                || !self.mir[call.block].terminator().source_info.span.is_desugaring(rustc_span::DesugaringKind::QuestionMark) {return None}
            self.straight(call,def)?;
            if self.tcx.is_lang_item(v.def_id,rustc_hir::LangItem::ControlFlowContinue) {
                Choice::Continue
            } else {
                Choice::Residual
            }
        } else if self.tcx.is_lang_item(v.def_id,rustc_hir::LangItem::PollReady) &&
            p.as_local().and_then(|l|self.definitions.get(&l)).is_some_and(|defs|
                matches!(defs.as_slice(),[call] if self.mir.source_info(*call).span.is_desugaring(rustc_span::DesugaringKind::Await)
                    && matches!(self.term(*call),Some(TerminatorKind::Call{func,destination,..})
                        if destination==p && func.const_fn_def().is_some_and(|(id,_)|self.tcx.is_lang_item(id,rustc_hir::LangItem::FuturePoll)))
                    && self.straight(*call,def).is_some())) {
            Choice::AwaitReady
        } else if p.as_local().and_then(|l|self.definitions.get(&l))
            .is_some_and(|defs|matches!(defs.as_slice(),[call] if self.raw.mir.steps[&loc(*call)].for_next && self.straight(*call,def).is_some())) {
            Choice::Next(v.name.to_string())
        } else {
            self.tuple_test(*p,def,v.name.as_str()).unwrap_or_else(||Choice::Variant(v.name.to_string()))
        };
        let tested = match choice {
            Choice::Variant(_) => self.pattern_subject(split, def, *p, v.def_id),
            _ => None,
        };
        Some(Cue::Enum {
            source,
            tested,
            def: format!("{def:?}"),
            value: d.val.to_string(),
            selected: v.def_id,
            subjects: None,
            choice,
        })
    }
}

impl Compiler<'_, '_> {
    // The built-in assert! branches on the student's operand. Its
    // SwitchInt can have a root syntax context, even when the failure
    // call has several levels of expansion (including formatting).
    // Look through the failure path, never through a second choice.
    // An ordinary if followed by a panic is a real source branch.
    pub(super) fn passing_assertion(&self, split: Location, leg: Location) -> Option<Cue> {
        if let Some(cue) = self.assertion_success(split, leg) {
            return Some(cue);
        }
        let TerminatorKind::SwitchInt { discr, targets } = self.term(split)? else {
            return None;
        };
        let test = self.mir.source_info(split).span;
        if !self.real_edge(split, leg) || test.is_dummy() || !discr.ty(self.mir, self.tcx).is_bool() {
            return None;
        }
        let yes = targets.target_for_value(1);
        let no = targets.target_for_value(0);
        if yes == no || (leg.block != yes && leg.block != no) {
            return None;
        }
        let mut block = if leg.block == yes { no } else { yes };
        let mut seen = BTreeSet::new();
        while seen.insert(block) && block != leg.block {
            let at = self.mir.terminator_loc(block);
            let Some(TerminatorKind::Call { func, target: None, .. }) = self.term(at) else {
                let mut next = self.next.get(&at)?.iter().copied().filter(|&z| self.real_edge(at, z));
                block = next.next()?.block;
                if next.next().is_some() {
                    return None;
                }
                continue;
            };
            let (id, _) = func.const_fn_def()?;
            let lang = self.tcx.lang_items();
            if ![lang.panic_fn(), lang.panic_fmt(), lang.panic_display()].contains(&Some(id)) {
                return None;
            }
            let report = self.mir.source_info(at).span;
            let expansion = report.macro_backtrace().find(|frame| {
                frame.macro_def_id.is_some_and(|id| self.tcx.is_diagnostic_item(
                    rustc_span::Symbol::intern("assert_macro"), id))
            })?;
            let origin = expansion.call_site;
            if !origin.contains(test) && !origin.source_callsite().contains(test.source_callsite()) {
                return None;
            }
            // A condition in an argument of assert! can itself have a
            // branch. Only the compiler-generated test of the complete
            // argument selects the reporter. Unary ! can swap the edges.
            let owner = self.tcx.local_def_id_to_hir_id(self.mir.source.def_id().expect_local()).owner;
            let mut checks = self.tcx.hir_owner_nodes(owner).nodes.iter().filter_map(|node| {
                use rustc_hir::{ExprKind, Node, UnOp};
                let Node::Expr(e) = node.node else { return None };
                let ExprKind::If(mut condition, _, None) = e.kind else { return None };
                let check = e.span.ctxt().outer_expn().expn_data();
                if check.macro_def_id != expansion.macro_def_id || check.call_site != origin {
                    return None;
                }
                let mut fails = true;
                loop {
                    match condition.kind {
                        ExprKind::DropTemps(arg) => condition = arg,
                        ExprKind::Unary(UnOp::Not, arg) => {
                            fails = !fails;
                            condition = arg;
                        }
                        _ => break,
                    }
                }
                (condition.span.source_equal(test) && (leg.block == yes) != fails).then_some(())
            });
            checks.next()?;
            if checks.next().is_some() {
                return None;
            }
            return Some(Cue::AssertSuccess { mac: "assert", failure: format!("{at:?}") });
        }
        None
    }

    // The previous assertion's normal continuation can contain a new
    // comparison. An anonymous "the comparison" would appear to refer
    // to that second expression. Verify the standard macro identity
    // and a diverging failure call in the very same expansion.
    pub(super) fn assertion_success(&self, split: Location, leg: Location) -> Option<Cue> {
        use rustc_span::sym;
        let expn = self.mir[split.block]
            .terminator()
            .source_info
            .span
            .ctxt()
            .outer_expn();
        let id = expn.expn_data().macro_def_id?;
        let mac = if self.tcx.is_diagnostic_item(sym::assert_eq_macro, id) {
            "assert_eq"
        } else if self.tcx.is_diagnostic_item(sym::assert_ne_macro, id) {
            "assert_ne"
        } else {
            return None;
        };
        let TerminatorKind::SwitchInt { discr, .. } = self.term(split)? else {
            return None;
        };
        let legs = self.next.get(&split)?;
        if legs.len() != 2 || !self.real_edge(split, leg) || !discr.ty(self.mir,self.tcx).is_bool() {
            return None;
        }
        // Evaluating a written message argument can call functions or
        // drop values before reaching the generated failure reporter.
        // Follow the unique normal route. Never infer a result from the
        // polarity of the underlying equality test or from cleanup.
        let mut block = legs.iter().find(|&&x| x != leg)?.block;
        let mut seen = BTreeSet::new();
        while seen.insert(block) && block != leg.block && !self.mir[block].is_cleanup {
            let end = self.mir.terminator_loc(block);
            let term = self.mir[block].terminator();
            if let TerminatorKind::Call { func, target: None, .. } = &term.kind {
                let (report,_) = func.const_fn_def()?;
                if term.source_info.span.ctxt().outer_expn() != expn
                    || self.tcx.def_path_str(report) != "core::panicking::assert_failed"
                {
                    return None;
                }
                return Some(Cue::AssertSuccess {
                    mac,
                    failure: format!("{end:?}"),
                });
            }
            let mut next = self.next.get(&end)?.iter().filter(|&&to|
                self.real_edge(end, to) && !self.mir[to.block].is_cleanup);
            block = next.next()?.block;
            if next.next().is_some() { return None; }
        }
        None
    }
}


// Qualify a use by the source test, not by reevaluating either value
// at that use. Only the operator on the defining statement counts.
// This also covers an overloaded comparison lowered to a trait call.
impl<'tcx> Compiler<'_, 'tcx>{
    // The comparison introduced for a slice pattern is about length.
    // A successful length test alone does not imply a pattern match
    // (for example, [Some(x), ..] still has to test the element).
    pub(super) fn slice_length(&self, def: Location) -> Option<(SliceLength, Option<Place<'tcx>>)> {
        let (_, Rvalue::BinaryOp(op @ (BinOp::Eq | BinOp::Ge), pair)) = self.assignment(def)? else {
            return None;
        };
        let span = self.mir.source_info(def).span;
        if span.is_dummy() || span.from_expansion() {
            return None;
        }
        let read = |p: Place<'_>, use_at: Location| {
            let local = p.as_local()?;
            let &[at] = self.definitions.get(&local)?.as_slice() else { return None };
            if at.block != use_at.block || at.statement_index >= use_at.statement_index
                || self.exposed.contains(&local) || self.mir.local_decls[local].is_user_variable()
                || !self.mir.source_info(at).span.source_equal(span) {
                return None;
            }
            Some((at, &self.assignment(at)?.1))
        };
        let (mut at, mut lhs) = read(pair.0.place()?, def)?;
        if let Rvalue::Use(temp) = lhs {
            (at, lhs) = read(temp.place()?, at)?;
        }
        let Rvalue::UnaryOp(UnOp::PtrMetadata, pointer) = lhs else { return None };
        let reference = match pointer {
            Operand::Copy(p) if matches!(p.ty(self.mir,self.tcx).ty.kind(),
                ty::Ref(_, t, _) if t.is_slice()) => Some(*p),
            // For &mut [T] rustc reads the length via a fresh raw
            // pointer. It doesn't copy or move the unique reference.
            Operand::Move(p) => {
                let (_, Rvalue::RawPtr(_, q)) = read(*p, at)? else { return None };
                if !q.ty(self.mir, self.tcx).ty.is_slice() { return None }
                None
            }
            _ => return None,
        };
        let rhs = if let Some(n) = pair.1.constant() {
            n
        } else {
            let (_, Rvalue::Use(Operand::Constant(n))) = read(pair.1.place()?, def)? else { return None };
            n
        };
        let count = usize::try_from(rhs.const_.try_to_scalar_int()?.to_bits_unchecked()).ok()?;
        let line = self.tcx.sess.source_map().lookup_char_pos(self.mir.source_info(at).span.lo()).line;
        Some((SliceLength { line, count, minimum: *op == BinOp::Ge }, reference))
    }

    pub(super) fn written_comparison(&self,def:Location)->Option<String>{
        use rustc_hir::{Expr,ExprKind,intravisit::{self,Visitor}};
        let span=self.mir.source_info(def).span;
        if span.is_dummy() || span.from_expansion(){return None}
        let operator=match self.assignment(def){
            Some((_,Rvalue::BinaryOp(bin,_)))=>match bin{
                BinOp::Eq=>"eq",BinOp::Ne=>"ne",BinOp::Lt=>"lt",
                BinOp::Gt=>"gt",BinOp::Ge=>"ge",BinOp::Le=>"le",_=>return None
            }.to_owned(),
            _=>{
                let TerminatorKind::Call{func,..}=self.term(def)? else{return None};
                let (callee,_)=func.const_fn_def()?;
                self.tcx.item_name(callee).to_string()
            }
        };
        struct Binary(rustc_span::Span,String,usize,Option<(u32,bool)>);
        impl<'v> Visitor<'v> for Binary{
            fn visit_expr(&mut self,e:&'v Expr<'v>){
                if let ExprKind::Binary(op,_,right)=e.kind{
                    if !e.span.from_expansion() && self.0.with_parent(None)==e.span.with_parent(None)
                        && format!("{:?}",op.node).to_ascii_lowercase()==self.1{
                        self.2+=1;
                        if let ExprKind::Lit(lit)=right.kind{
                            self.3=match lit.node{
                                rustc_ast::LitKind::Byte(b)=>Some((b.into(),true)),
                                rustc_ast::LitKind::Char(c) if c.is_alphanumeric()=>Some((c as u32,false)),
                                _=>None,
                            };
                        }
                    }
                }
                intravisit::walk_expr(self,e)
            }
        }
        let body=self.tcx.hir_maybe_body_owned_by(self.mir.source.def_id().as_local()?)?;
        let mut check=Binary(span,operator,0,None);
        check.visit_body(body);
        if check.2!=1{return None}
        let text=self.tcx.sess.source_map().span_to_snippet(span).ok()?;
        // Check the HIR byte or character literal against the typed
        // scalar that the MIR comparison actually uses.
        let quoted=if let Some((n,byte))=check.3{
            let (_,Rvalue::BinaryOp(_,pair))=self.assignment(def)? else{return None};
            let constant=pair.1.constant()?;
            constant.const_.ty()==(if byte{self.tcx.types.u8}else{self.tcx.types.char}) &&
                constant.const_.try_to_scalar_int()?.to_bits_unchecked()==u128::from(n)
        }else{false};
        if text.len()>52 || text.split_whitespace().count()>6 || !text.chars().all(|c|
            c.is_alphanumeric() || " ._()[]{},&*<>!=-".contains(c) || quoted && c=='\'') || text.contains(".."){return None}
        Some(text)
    }
}
