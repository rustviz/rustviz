//! Some calls have no result arrow. Prove both producers and the exact
//! replacement before asking for a place on an existing participant dot.
use super::*;
use crate::row_space::RowOf;

struct Input<'tcx> {
    owner: Named,
    value: WrittenValue,
    reference: (Place<'tcx>, String),
    path: Vec<Location>,
    question: bool,
}

impl<'tcx> Compiler<'_, 'tcx> {
    // The callee is a copy of a named function pointer. A label for
    // that binding does not identify the underlying function item.
    fn replacement_fn_input(
        &self,
        saved: Place<'tcx>,
        [rhs, producer, drop]: [Location; 3],
    ) -> Option<Input<'tcx>> {
        let TerminatorKind::Call {
            func: Operand::Move(callee),
            args,
            destination,
            target: Some(_),
            ..
        } = self.term(rhs)?
        else {
            return None;
        };
        let copy = self.prior(*callee, rhs)?;
        let (out, Rvalue::Use(Operand::Copy(p))) = self.assignment(copy)? else {
            return None;
        };
        let (ItemOrigin::Call { callee: via, .. }, ptr) = self.from_call(producer)? else {
            return None;
        };
        let owner = self.named(*p)?;
        if *destination != saved
            || !args.is_empty()
            || out != callee
            || p.as_local().is_none()
            || !matches!(p.ty(self.mir, self.tcx).ty.kind(), ty::FnPtr(..))
            || self.run(copy, rhs)? != 1
            || self.run(rhs, producer)? == 0
            || self.run(producer, drop)? == 0
            || self.branch(drop).is_some()
            || self.mir.source_info(producer).span.from_expansion()
            || self.mir.source_info(producer).span.lo() != self.mir.source_info(drop).span.lo()
            || self
                .tcx
                .sess
                .source_map()
                .span_to_snippet(self.mir.source_info(rhs).span)
                .ok()?
                != format!("{}()", owner.name)
        {
            return None;
        }
        Some(Input {
            value: WrittenValue::Returned(owner.name.clone()),
            owner,
            reference: (ptr, via),
            path: vec![copy, rhs, producer],
            question: false,
        })
    }

    // The reference is the success payload itself. Recheck the tag,
    // Continue edge and projection with the existing supply proof.
    fn question_input(
        &self,
        saved: Place<'tcx>,
        [rhs, producer, drop]: [Location; 3],
    ) -> Option<Input<'tcx>> {
        let (ptr, Rvalue::Use(Operand::Move(success))) = self.assignment(producer)? else {
            return None;
        };
        let dest = self.name_projection(*ptr, 0, "the success value".into())?;
        let mut path = Vec::new();
        let Supply::Payload {
            question: true,
            call: branch,
            split,
            leg,
            part: None,
            ..
        } = self.projected_input(*success, producer, &dest, &mut path)?
        else {
            return None;
        };
        let TerminatorKind::Call { args, .. } = self.term(branch)? else {
            return None;
        };
        let [input] = args.as_ref() else { return None };
        let Operand::Move(original) = input.node else {
            return None;
        };
        let ty::Adt(adt, _) = original.ty(self.mir, self.tcx).ty.kind() else {
            return None;
        };
        let via = self.prior(original, branch)?;
        let (ItemOrigin::Call { callee, .. }, result) = self.from_call(via)? else {
            return None;
        };
        let (ItemOrigin::Call { callee: value, .. }, source) = self.from_call(rhs)? else {
            return None;
        };
        if !(self.tcx.lang_items().option_type() == Some(adt.did())
            || self
                .tcx
                .is_diagnostic_item(rustc_span::sym::Result, adt.did()))
            || original.as_local().is_none()
            || result != original
            || source != saved
            || self.run(rhs, via)? == 0
            || self.run(via, branch)? == 0
            || self.branch(drop)? != (split, leg)
            || self.run(leg, drop)? == 0
            || self.mir.source_info(via).span.lo() != self.mir.source_info(drop).span.lo()
            || self.mir.source_info(via).span.from_expansion()
            || self.mir.source_info(branch).span.source_callsite().lo()
                != self.mir.source_info(via).span.lo()
        {
            return None;
        }
        let owner = self.name_projection(saved, 0, format!("{value}’s result"))?;
        let mut route = vec![rhs, via, branch, split];
        route.extend(path.into_iter().filter(|&p| p != branch));
        route.push(producer);
        Some(Input {
            owner,
            value: WrittenValue::Returned(value),
            reference: (*ptr, callee),
            path: route,
            question: true,
        })
    }

    // In pair(x).1 = next, rustc saves the moved input before
    // evaluating the destination. Only a single normal continuation
    // connects this source dot to the destruction of the old field.
    fn replacement_move_input(
        &self,
        saved: Place<'tcx>,
        [rhs, producer, drop]: [Location; 3],
    ) -> Option<Input<'tcx>> {
        let (out, Rvalue::Use(op @ Operand::Move(source))) = self.assignment(rhs)? else {
            return None;
        };
        let slot = saved.as_local()?;
        let TerminatorKind::Call {
            func,
            call_source: CallSource::Normal,
            ..
        } = self.term(producer)?
        else {
            return None;
        };
        // Methods have their own receiver proof and, where available,
        // their own replacement caption. Never duplicate that caption.
        if *out != saved
            || self.mir.local_decls[slot].is_user_variable()
            || self.names.contains_key(&slot)
            || self.definitions.get(&slot)?.as_slice() != [rhs]
            || self.passing(op)? != Pass::Move
            || !self.names.contains_key(&source.local)
            || !source
                .projection
                .iter()
                .all(|e| matches!(e, ProjectionElem::Field(..)))
            || self
                .tcx
                .opt_associated_item(func.const_fn_def()?.0)
                .is_some_and(|m| m.is_method())
            || self.mir.source_info(producer).span.from_expansion()
            || self.mir.source_info(producer).span.lo() != self.mir.source_info(drop).span.lo()
            || self.run(rhs, producer)? == 0
            || self.run(producer, drop)? == 0
            || self.branch(rhs) != self.branch(drop)
        {
            return None;
        }
        let (ItemOrigin::Call { callee, .. }, ptr) = self.from_call(producer)? else {
            return None;
        };
        let owner = self.named(*source)?;
        Some(Input {
            value: WrittenValue::Moved(owner.clone()),
            owner,
            reference: (ptr, callee),
            path: vec![rhs, producer],
            question: false,
        })
    }

    fn indirect_replacement(
        &self,
        store: Location,
        replay: &mut Option<Option<runtime::Replay<'tcx>>>,
    ) -> Option<(Fact, Replacement, Vec<Location>)> {
        let &[drop] = self.prev.get(&store)?.as_slice() else {
            return None;
        };
        let TerminatorKind::Drop {
            place,
            replace: true,
            target,
            ..
        } = *self.term(drop)?
        else {
            return None;
        };
        let [ProjectionElem::Deref, ProjectionElem::Field(..), tail @ ..] = &place.projection[..]
        else {
            return None;
        };
        if !tail.iter().all(|e| matches!(e, ProjectionElem::Field(..)))
            || !matches!(self.mir.local_decls[place.local].ty.kind(),ty::Ref(_,_,m) if m.is_mut())
            || self.mir[drop.block].is_cleanup
            || !self.reachable.contains(&drop)
        {
            return None;
        }
        let (dest, Rvalue::Use(Operand::Move(saved))) = self.assignment(store)? else {
            return None;
        };
        let span = self.mir.source_info(store).span;
        if target.start_location() != store
            || *dest != place
            || saved.as_local().is_none()
            || span.from_expansion()
            || !span.source_equal(self.mir.source_info(drop).span)
            || self.branch(drop) != self.branch(store)
        {
            return None;
        }
        let producer = self.prior_value(Place::from(place.local), drop, true)?;
        let rhs = self.prior(*saved, store)?;
        if self.mir.source_info(rhs).span.from_expansion()
            || self.tcx.row_of(self.mir.source_info(rhs).span) != self.tcx.row_of(span)
            || self.mir[rhs.block].is_cleanup
            || self.mir[producer.block].is_cleanup
        {
            return None;
        }
        // The dot may collect multiple operations on the same line.
        // Reject a second replacement or a different question on it.
        let row = self.tcx.row_of(span);
        if self.mir.basic_blocks.iter_enumerated().any(|(bb, data)| {
            let at = self.mir.terminator_loc(bb);
            let t = data.terminator();
            if data.is_cleanup || at == drop || self.tcx.row_of(t.source_info.span) != row {
                return false;
            }
            match &t.kind {
                TerminatorKind::Drop { replace: true, .. } => true,
                TerminatorKind::Call { func, .. }
                    if func.const_fn_def().is_some_and(|(d, _)| {
                        self.tcx
                            .is_lang_item(d, rustc_hir::LangItem::TryTraitBranch)
                    }) =>
                {
                    t.source_info.span.source_callsite().lo() != span.lo()
                }
                _ => false,
            }
        }) {
            return None;
        }
        let steps = [rhs, producer, drop];
        let mut input = if self.assignment(rhs).is_some() {
            self.replacement_move_input(*saved, steps)?
        } else if !tail.is_empty() {
            return None;
        } else if self.assignment(producer).is_some() {
            self.question_input(*saved, steps)?
        } else {
            self.replacement_fn_input(*saved, steps)?
        };
        let slot = PlaceId::new(self.tcx, place);
        let mut old = self.retained_replacement(
            [drop, store],
            input.reference,
            &PlaceId::new(self.tcx, *saved),
            &slot,
            &[],
            replay,
        )?;
        old.question = input.question;
        if let WrittenValue::Moved(source) = &input.value {
            // The store transfers the saved value. The named source
            // has already moved before the left-hand call.
            old.staged = Some(source.name.clone());
        }
        let label = if old.question {
            format!("the target of the reference in {}’s result", old.via)
        } else {
            format!("the target of the reference returned by {}", old.via)
        };
        let lhs = self.name_projection(place, 1, label)?.name;
        let prior = ReplacedValue {
            drop,
            block: old.block,
            lhs,
            value: input.value,
        };
        let fact = Fact::IndirectWrite {
            slot,
            anchor: input.owner,
            via: WriteRoute::Assignment,
            replaced: Some(Box::new(prior)),
        };
        input.path.extend([drop, store]);
        Some((fact, old, input.path))
    }

    // Called from the ordinary indirect-write check, both at discovery
    // and when re-binding the exact fact and route to the MIR occurrence.
    pub(in super::super) fn returned_write(
        &self,
        at: Location,
    ) -> Option<(Fact, Vec<Location>, Option<Location>)> {
        let (fact, _, route) = self.indirect_replacement(at, &mut None)?;
        Some((fact, route, None))
    }

    pub(super) fn describe_returned_write(
        &self,
        p: &mut Proven,
        replay: &mut Option<Option<runtime::Replay<'tcx>>>,
    ) {
        let Fact::IndirectWrite {
            via: WriteRoute::Assignment,
            replaced: Some(_),
            ..
        } = &p.fact
        else {
            return;
        };
        let MarkWitness::Point(Cut::At(at)) = p.domain.witness else {
            return;
        };
        let Some((fact, old, route)) = self.indirect_replacement(at, replay) else {
            return;
        };
        if fact == p.fact && route == p.route {
            p.execution.through = Some(Box::new(old));
        }
    }
}
