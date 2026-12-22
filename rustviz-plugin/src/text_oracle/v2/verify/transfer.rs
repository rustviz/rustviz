//! Transfers, including staging through compiler temporaries. The
//! source operand decides move/copy. MIR may consume the scratch local
//! with Move even when it was filled by copying a named binding.
use super::*;

/// One dot may expose the last uses of two different references
/// in the same holder. Match each liveness proof to the actual
/// borrow expression, separately from activation and call return.
pub(super) fn receiver_limits(proofs: &mut [Proven]) {
    let mut changes = Vec::new();
    for p in proofs.iter() {
        let Some(ArgumentRead {
            method,
            expression,
            source:
                ArgumentSource::Reassigned {
                    reborrow,
                    replacement,
                    ..
                },
            ..
        }) = &p.execution.argument_read
        else {
            continue;
        };
        let Fact::Reserve { loan, .. } = p.fact() else {
            continue;
        };
        let MarkWitness::Point(Cut::At(issue)) = p.domain.witness else {
            continue;
        };
        changes.push((
            loan.source.id.local,
            issue,
            *replacement,
            *reborrow,
            method.clone(),
            expression.clone(),
        ));
    }
    if changes.is_empty() {
        return;
    }
    for p in proofs {
        let MarkWitness::Point(Cut::At(at)) = p.domain.witness else {
            continue;
        };
        let holder = match p.fact() {
            Fact::DirectLimit {
                holder,
                limit: ReferenceLimitKind::Current,
                exposed: false,
            }
            | Fact::LastUse { holder, .. }
                if holder.id.projection.is_empty() =>
            {
                holder.id.local
            }
            _ => continue,
        };
        let mut matching = changes.iter().filter(|(local, issue, _, read, ..)| {
            *local == holder && (at == *issue || at == *read)
        });
        let Some((_, issue, write, read, method, expression)) = matching.next() else {
            continue;
        };
        if matching.next().is_some() {
            continue;
        }
        p.execution.receiver_limit = Some(if at == *issue {
            ReceiverLimit::Old(method.clone())
        } else {
            ReceiverLimit::New(expression.clone())
        });
        p.evidence.push_str(&format!(
            "; uses of {holder:?} at {issue:?} and {read:?} separated by {write:?}"
        ));
    }
}

// Only called for the compiler's Iterator::next desugaring. Follow
// its actual mutable reference, including the compiler's reborrow.
pub(super) fn iterator(mir: &Body<'_>, at: Location, mut l: Local) -> Option<Local> {
    for stmt in mir[at.block].statements[..at.statement_index].iter().rev() {
        let StatementKind::Assign(a) = &stmt.kind else {
            continue;
        };
        if a.0.local != l {
            continue;
        }
        if a.0.as_local() != Some(l) {
            return None;
        }
        let Rvalue::Ref(_, BorrowKind::Mut { .. }, q) = a.1 else {
            return None;
        };
        if let Some(iter) = q.as_local() {
            return Some(iter);
        }
        if !matches!(&q.projection[..], [ProjectionElem::Deref]) {
            return None;
        }
        l = q.local;
    }
    None
}

impl<'tcx> Compiler<'_, 'tcx> {
    // Destructuring a caller argument is lowered to a prefix of
    // assignments from the otherwise unnamed MIR parameter. Require
    // that exact field, before any call or modification of the argument.
    pub(super) fn pattern(
        &self,
        at: Location,
        dest: &Named,
        rv: &Rvalue<'tcx>,
    ) -> Option<PatternField> {
        if at.block != START_BLOCK || self.raw.mir.closure_body || !dest.id.projection.is_empty() {
            return None;
        }
        let (p, borrowed) = match rv {
            Rvalue::Use(op) => (op.place()?, false),
            Rvalue::Ref(_, BorrowKind::Shared | BorrowKind::Mut { .. }, q) => (*q, true),
            _ => return None,
        };
        if !self.mir.args_iter().any(|l| l == p.local)
            || self.raw.mir.names.contains_key(&p.local.as_u32())
        {
            return None;
        }
        let indirect = matches!(p.projection.first(), Some(ProjectionElem::Deref));
        let mut components = Vec::new();
        let mut index = false;
        for (i, (base, proj)) in p.iter_projections().enumerate() {
            let ty = base.ty(self.mir, self.tcx).ty;
            match proj {
                ProjectionElem::Deref if i == 0 && ty.is_ref() => continue,
                ProjectionElem::Field(f, _) => {
                    components.push(match ty.kind() {
                        ty::Tuple(_) => f.index().to_string(),
                        ty::Adt(d, _) if d.is_struct() => {
                            d.non_enum_variant().fields[f].name.to_string()
                        }
                        _ => return None,
                    });
                }
                ProjectionElem::ConstantIndex {
                    offset,
                    from_end: false,
                    ..
                } if ty.is_array() && !indirect && p.projection.len() == 1 => {
                    index = true;
                    components.push(format!("element {offset}"));
                }
                ProjectionElem::Subslice {
                    from,
                    to,
                    from_end: false,
                } if ty.is_array() && !indirect && p.projection.len() == 1 => {
                    index = true;
                    components.push(format!("elements {from}..{to}"));
                }
                _ => return None,
            }
        }
        if components.is_empty() {
            return None;
        }
        let field = components.join(".");
        if self.mir[at.block].statements[..at.statement_index]
            .iter()
            .any(|s| matches!(&s.kind,StatementKind::Assign(a) if a.0.local==p.local))
        {
            return None;
        }
        let copied=matches!(rv,Rvalue::Use(Operand::Copy(_)));
        if !borrowed && copied!=self.tcx.type_is_copy_modulo_regions(self.mir.typing_env(self.tcx),
            self.tcx.erase_and_anonymize_regions(p.ty(self.mir,self.tcx).ty)){return None}
        Some(PatternField {
            copied,arrival:None,last_input:false,
            index,
            source: PlaceId::new(self.tcx, p),
            arg: p.local.index(),
            field,
            indirect,
            borrowed,
        })
    }
    fn classify(
        &self,
        op: &Operand<'tcx>,
        source: Named,
        to: Destination,
        operand: usize,
    ) -> Option<Fact> {
        let ty = self
            .tcx
            .erase_and_anonymize_regions(op.ty(self.mir, self.tcx));
        let copy = self
            .tcx
            .type_is_copy_modulo_regions(self.mir.typing_env(self.tcx), ty);
        match op {
            Operand::Copy(_) if copy => Some(Fact::Copy {
                source,
                to,
                operand,
            }),
            Operand::Move(_) if !copy => Some(Fact::Move {
                source,
                to,
                operand,
            }),
            _ => None,
        }
    }

    // The operand is a Some payload from the normal return of
    // Iterator::next. Its local is not the loop's iterator. Require a
    // straight path to the discriminant and the actual selected edge.
    pub(super) fn item(&self, at: Location, p: Place<'tcx>) -> Option<(Local, Named, Location)> {
        let [ProjectionElem::Downcast(_, v), ProjectionElem::Field(f, _)] = &p.projection[..]
        else {
            return None;
        };
        if f.index() != 0 {
            return None;
        }
        let ty::Adt(adt, _) = self.mir.local_decls[p.local].ty.kind() else {
            return None;
        };
        if !self
            .tcx
            .is_lang_item(adt.variant(*v).def_id, rustc_hir::LangItem::OptionSome)
        {
            return None;
        }
        let &[call] = self.definitions.get(&p.local)?.as_slice() else {
            return None;
        };
        if !self.raw.mir.steps[&loc(call)].for_next {
            return None;
        }
        let TerminatorKind::Call {
            args,
            destination,
            target: Some(t),
            ..
        } = self.term(call)?
        else {
            return None;
        };
        if destination.as_local() != Some(p.local) {
            return None;
        }
        let iter = iterator(self.mir, call, args.first()?.node.place()?.as_local()?)?;
        if !self.iterators.contains(&iter) {
            return None;
        }
        let (switch, edge) = self.branch(at)?;
        self.straight(t.start_location(), switch)?;
        let TerminatorKind::SwitchInt { discr, targets } = self.term(switch)? else {
            return None;
        };
        let tag = discr.place()?.as_local()?;
        let &[test] = self.definitions.get(&tag)?.as_slice() else {
            return None;
        };
        self.straight(t.start_location(), test)?;
        self.straight(test, switch)?;
        let (_, Rvalue::Discriminant(q)) = self.assignment(test)? else {
            return None;
        };
        let value = adt.discriminant_for_variant(self.tcx, *v).val;
        if q.as_local() != Some(p.local) || targets.target_for_value(value) != edge.block {
            return None;
        }
        let source = Named {
            components: vec![],
            id: PlaceId::new(self.tcx, p),
            name: "the iterator item".into(),
            ty: self.category(p.ty(self.mir, self.tcx).ty),
        };
        Some((iter, source, call))
    }

    // If the destination is anonymous or the staging chain cannot
    // be proved, retain just the operand's effect on its source. This
    // is a separate, weaker answer and loses to a proven arrow.
    pub(super) fn outgoing(
        &self,
        at: Location,
        p: &PlaceId,
        slot: &SourceSlot,
    ) -> Option<(Fact, usize)> {
        let mut operands = Vec::new();
        if let Some((_, rv)) = self.assignment(at) {
            match rv {
                Rvalue::Use(op) | Rvalue::Cast(_, op, _) => operands.push(op),
                Rvalue::Aggregate(_, ops) => operands.extend(ops.iter()),
                _ => return None,
            }
        } else if let Some(TerminatorKind::Call { args, .. }) = self.term(at) {
            operands.extend(args.iter().map(|arg| &arg.node));
        }
        let mut selected = operands.into_iter().enumerate().filter_map(|(i, op)| {
            let place = op.place()?;
            let src = self.named(place).or_else(|| {
                if place.projection.is_empty() {
                    return None;
                }
                if self.mir.local_decls[place.local].ty.is_raw_ptr()
                    && place.projection[..] == [ProjectionElem::Deref]
                    && matches!(op, Operand::Copy(_))
                {
                    let pointer = self.named(Place::from(place.local))?;
                    return self.name_projection(place, 1, format!("*{}", pointer.name));
                }
                if matches!(op, Operand::Copy(_))
                    && matches!(
                        &place.projection[..],
                        [ProjectionElem::Field(..), ProjectionElem::Index(_)]
                    )
                {
                    if let Some(source) = self.direct_place(place) {
                        return Some(source);
                    }
                }
                // Reading a union field says nothing about the
                // initialization or availability of its siblings.
                if let [prefix @ .., ProjectionElem::Field(i, _)] = &place.projection[..] {
                    let base = Place {
                        local: place.local,
                        projection: self.tcx.mk_place_elems(prefix),
                    };
                    if let ty::Adt(adt, _) = base.ty(self.mir, self.tcx).ty.kind() {
                        if adt.is_union() && matches!(op, Operand::Copy(_)) {
                            let union = self.named(base)?;
                            let field = adt.non_enum_variant().fields[*i].name;
                            return self.name_projection(
                                place,
                                place.projection.len(),
                                format!("field {field} of union {}", union.name),
                            );
                        }
                    }
                }
                self.temporary_subject(at, place)
                    .or_else(|| self.anonymous_storage(at, place))
                    .or_else(|| self.anonymous_component(place))
            })?;
            if !p.contains(&src.id) {
                return None;
            }
            match slot {
                SourceSlot::Place(id) if *id == src.id => {}
                SourceSlot::Operand(k) if *k == i => {}
                _ => return None,
            }
            let to=if self.future_parameter(place).is_some(){
                let (dest,Rvalue::Use(input))=self.assignment(at)? else{return None};
                if input.place()!=Some(place) || dest.as_local().is_none(){return None}
                Destination::Place(self.named(*dest)?)
            }else if self.environment(place).is_some() &&
                matches!(self.assignment(at),Some((dst,Rvalue::Use(input)))
                    if dst.as_local()==Some(RETURN_PLACE) && input.place()==Some(place)) &&
                self.returns_intact(at) {
                Destination::Return
            }else{Destination::Unspecified};
            Some((self.classify(op, src, to, i)?, i))
        });
        let first = selected.next()?;
        selected.next().is_none().then_some(first)
    }

    fn supplied(&self, from: &Target, p: Place<'tcx>) -> Option<Named> {
        let source = self.named(p)?;
        // A column may represent the whole enclosing value. Preserve
        // the actual MIR projection in both templates.
        matches!(from,Target::Place(id) if id.contains(&source.id)).then_some(source)
    }
    // A linear normal run and the first actual use. A replacement
    // drop or bounds check can intervene. A call may intervene only
    // for a local whose address never escapes into another operation.
    pub(super) fn consumer(&self, start: Location, p: Place<'tcx>) -> Option<Location> {
        let l = p.as_local()?;
        if self.mir.local_decls[l].is_user_variable()
            || self.raw.mir.names.contains_key(&l.as_u32())
            || self.definitions.get(&l)?.as_slice() != [start]
            || l.index() <= self.mir.arg_count
        {
            return None;
        }
        let mut at = start;
        for _ in 0..self.next.len() {
            let [next] = self.next.get(&at)?.as_slice() else {
                return None;
            };
            if self.prev.get(next)?.len() != 1 || *next == start {
                return None;
            }
            at = *next;
            let s = &self.raw.mir.steps[&loc(at)];
            let n = s.operands.iter().filter(|o| o.0 == l.as_u32()).count();
            if n > 0 {
                return (n == 1
                    && s.inputs
                        .iter()
                        .filter(|i| {
                            i.local == l.as_u32()
                                && i.path == "_"
                                && matches!(i.mode.as_str(), "move" | "copy")
                        })
                        .count()
                        == 1)
                    .then_some(at);
            }
            if s.defs.contains(&l.as_u32()) || s.uses.contains(&l.as_u32()) {
                return None;
            }
            match self.term(at) {
                None
                | Some(
                    TerminatorKind::Drop { .. }
                    | TerminatorKind::Goto { .. }
                    | TerminatorKind::Assert { .. },
                ) => {}
                Some(TerminatorKind::Call {
                    target: Some(_), ..
                }) if !self.exposed.contains(&l) => {}
                _ => return None,
            }
        }
        None
    }
    // Standard formatting lowers to a tuple of references, followed by
    // reborrows of individual fields. Verify the exact tuple slot and
    // the compiler's FormatArgument type, even when several expressions
    // on one line refer to the same source. The expansion alone cannot
    // establish this relationship (e.g. a nested method argument).
    pub(super) fn formatting(&self, at: Location, loan: &Loan) -> Option<FormatUse> {
        if loan.kind != LoanKind::Shared || loan.receiver.is_some() {
            return None;
        }
        let (p, Rvalue::Ref(_, BorrowKind::Shared, _)) = self.assignment(at)? else {
            return None;
        };
        let packed = self.consumer(at, *p)?;
        let (tuple, Rvalue::Aggregate(kind, fields)) = self.assignment(packed)? else {
            return None;
        };
        let l = tuple.as_local()?;
        if !matches!(**kind, AggregateKind::Tuple)
            || self.definitions.get(&l)?.as_slice() != [packed]
        {
            return None;
        }
        // The macro can give its internal tuple a debug binding. Use
        // its expansion identity, never the spelling of that binding.
        let mac = self.mir.local_decls[l]
            .source_info
            .span
            .macro_backtrace()
            .filter_map(|e| e.macro_def_id)
            .find_map(|id| {
                if [
                    "std_panic_macro",
                    "core_panic_macro",
                    "core_panic_2021_macro",
                ]
                .iter()
                .any(|s| {
                    self.tcx
                        .is_diagnostic_item(rustc_span::Symbol::intern(s), id)
                }) {
                    return Some("panic");
                }
                [
                    "print", "println", "eprint", "eprintln", "format", "write", "writeln",
                ]
                .into_iter()
                .find(|name| {
                    self.tcx.is_diagnostic_item(
                        rustc_span::Symbol::intern(&format!("{name}_macro")),
                        id,
                    )
                })
            })?;
        let field = fields.iter().position(|op| op.place() == Some(*p))?;
        let mut cursor = packed;
        for _ in 0..256 {
            let [next] = self.next.get(&cursor)?.as_slice() else {
                return None;
            };
            if self.prev.get(next)?.len() != 1 || *next == packed {
                return None;
            }
            cursor = *next;
            if let Some((tmp, Rvalue::Ref(_, BorrowKind::Shared, src))) = self.assignment(cursor) {
                if src.local == l
                    && matches!(&src.projection[..],
                    [ProjectionElem::Field(f,_),ProjectionElem::Deref] if f.index()==field)
                {
                    if self.exposed.contains(&l) {
                        self.isolated_tuple(l, packed, cursor)?;
                    }
                    let builder = self.consumer(cursor, *tmp)?;
                    let TerminatorKind::Call {
                        args,
                        destination,
                        func,
                        ..
                    } = self.term(builder)?
                    else {
                        return None;
                    };
                    let [arg] = &args[..] else { return None };
                    let adt = destination.ty(self.mir, self.tcx).ty.ty_adt_def()?;
                    let (id, _) = func.const_fn_def()?;
                    if arg.node.place() != Some(*tmp)
                        || !self
                            .tcx
                            .is_lang_item(adt.did(), rustc_hir::LangItem::FormatArgument)
                        || id.is_local()
                        || !self.live_since(at, loan.index, loan.region, builder)
                    {
                        return None;
                    }
                    return Some(FormatUse {
                        mac: mac.to_owned(),
                        field,
                        packed,
                        reborrow: cursor,
                        builder,
                        passed: PlaceId::new(self.tcx, *tmp),
                    });
                }
            }
            if self.raw.mir.steps[&loc(cursor)].defs.contains(&l.as_u32()) {
                return None;
            }
        }
        None
    }
    // A fresh reference can be built in a scratch local, then put
    // straight into a tuple/struct. This names its original recipient,
    // never its current owner or the value of a dynamic subscript.
    pub(super) fn recipient(
        &self,
        issue: Location,
        end: Location,
        kind: LoanKind,
    ) -> Option<Named> {
        let (scratch, Rvalue::Ref(..)) = self.assignment(issue)? else {
            return None;
        };
        let store = self.consumer(issue, *scratch)?;
        self.straight(store, end)?;
        let (root, Rvalue::Aggregate(agg, ops)) = self.assignment(store)? else {
            return None;
        };
        if !matches!(agg.as_ref(), AggregateKind::Tuple | AggregateKind::Adt(..)) {
            return None;
        }
        let i = ops.iter().position(|op| op.place() == Some(*scratch))?;
        let mut field = PlaceId::local(root.as_local()?);
        field.projection.push(crate::facts::EndProjection::Field(i));
        let field = self.named(state::State::product_place(self, &field)?)?;
        if !matches!(
            (kind, field.ty),
            (LoanKind::Mutable, Category::MutRef) | (LoanKind::Shared, Category::SharedRef)
        ) {
            return None;
        }
        Some(field)
    }
    // The receiver can also be a generic parameter or a Box.
    // Only a concrete closure type justifies calling it a closure.
    pub(super) fn invocation_kind(
        &self,
        at: Location,
        func: &Operand<'tcx>,
    ) -> Option<InvocationKind> {
        let (id, _) = func.const_fn_def()?;
        let tr = Some(self.tcx.trait_of_assoc(id)?);
        let lang = self.tcx.lang_items();
        let TerminatorKind::Call { args, .. } = self.term(at)? else {
            return None;
        };
        let [arg, _] = &args[..] else { return None };
        let ty = arg.node.ty(self.mir, self.tcx);
        // An `async` closure is called through the AsyncFn traits.
        let async_closure = |ty: ty::Ty<'tcx>| ty.is_coroutine_closure()
            && [lang.async_fn_trait(), lang.async_fn_mut_trait(), lang.async_fn_once_trait()].contains(&tr);
        if async_closure(ty) || matches!(ty.kind(), ty::Ref(_, inner, _) if async_closure(*inner)) {
            return Some(InvocationKind::Closure);
        }
        let (kind, concrete) = if tr == lang.fn_once_trait() {
            (InvocationKind::FnOnce, ty.is_closure())
        } else {
            let ty::Ref(_, inner, m) = ty.kind() else {
                return None;
            };
            let kind = if tr == lang.fn_mut_trait() && m.is_mut() {
                InvocationKind::FnMut
            } else if tr == lang.fn_trait() && !m.is_mut() {
                InvocationKind::Fn
            } else {
                return None;
            };
            (kind, inner.is_closure())
        };
        Some(if concrete {
            InvocationKind::Closure
        } else {
            kind
        })
    }

    pub(super) fn invocation(&self, at: Location, func: &Operand<'tcx>) -> bool {
        self.invocation_kind(at, func).is_some()
    }

    // The second ABI operand of Fn::call is the arguments tuple,
    // not parameter 2 of the source closure.
    pub(super) fn call_input(
        &self,
        at: Location,
        func: &Operand<'tcx>,
        i: usize,
    ) -> Option<Destination> {
        if let Some(kind) = self.invocation_kind(at, func) {
            return (i == 0).then(|| Destination::Invocation {
                kind,
                at: format!("{at:?}"),
            });
        }
        // check_legal_trait_for_method_call rejects explicit
        // Drop methods. Distinguish the by-value diagnostic function
        // and require a destructor on this exact argument type.
        let explicit_drop = func
            .const_fn_def()
            .is_some_and(|(id, _)| self.tcx.is_diagnostic_item(rustc_span::sym::mem_drop, id))
            && matches!(self.term(at),Some(TerminatorKind::Call{args,..}) if i==0 && args.len()==1 &&
                args[0].node.ty(self.mir,self.tcx).ty_adt_def().is_some_and(|d|d.destructor(self.tcx).is_some()));
        let for_loop = i == 0 && self.mir.source_info(at).span.is_desugaring(rustc_span::DesugaringKind::ForLoop)
            && func.const_fn_def().is_some_and(|(id, _)| self.tcx.is_lang_item(id, rustc_hir::LangItem::IntoIterIntoIter));
        Some(Destination::Call {
            explicit_drop,
            for_loop,
            callee: self.callee(at, func)?,
            argument: i + 1,
            at: format!("{at:?}"),
        })
    }

    pub(super) fn capture_destination(
        &self,
        route: &mut Vec<Location>,
        dest: Place<'tcx>,
        kind: &AggregateKind<'tcx>,
        field: usize,
        to: &Target,
    ) -> Option<Destination> {
        if !matches!(kind, AggregateKind::Closure(..)) {
            return None;
        }
        if self.place_matches(to, dest) && dest.as_local() != Some(RETURN_PLACE) {
            return Some(Destination::Capture {
                closure: self.named(dest)?,
                field,
            });
        }
        let call = self.consumer(*route.last()?, dest)?;
        if *to != Target::Call(call) {
            return None;
        }
        let TerminatorKind::Call { func, args, .. } = self.term(call)? else {
            return None;
        };
        let argument = args.iter().position(|op| op.node.place() == Some(dest))? + 1;
        let callee = self.callee(call, func)?;
        route.push(call);
        // Match the actual closure operand to the *formal* type
        // parameter and the declared outlives predicate on that
        // same parameter. A different 'static argument is irrelevant.
        let static_bound = (|| {
            let (def, params) = func.const_fn_def()?;
            let sig = self
                .tcx
                .fn_sig(def)
                .instantiate_identity()
                .skip_norm_wip()
                .skip_binder();
            let ty::Param(param) = sig.inputs().get(argument - 1)?.kind() else {
                return None;
            };
            if params.type_at(param.index as usize) != dest.ty(self.mir, self.tcx).ty {
                return None;
            }
            self.tcx
                .predicates_of(def)
                .predicates
                .iter()
                .find_map(|(p, _)| {
                    let ty::ClauseKind::TypeOutlives(ty::OutlivesPredicate(t, r)) =
                        p.kind().skip_binder()
                    else {
                        return None;
                    };
                    (r.is_static() && matches!(t.kind(),ty::Param(q) if q==param))
                        .then_some(param.index)
                })
        })();
        Some(Destination::CapturedArgument {
            static_bound,
            at: format!("{call:?}"),
            callee,
            argument,
            field,
        })
    }

    /// Prove the input is consumed by this invocation. Two uses of
    /// *r with the same MIR place need not use the same reference.
    pub(super) fn argument_read(&self, p: &Proven) -> Option<ArgumentRead> {
        let Fact::Reserve {
            loan,
            aggregate: None,
            slice_coercion: false,
        } = p.fact()
        else {
            return None;
        };
        let MarkWitness::Point(Cut::At(issue)) = p.domain.witness else {
            return None;
        };
        let index = loan.index?;
        let (&start, data) = self.bwf.borrow_set.location_map().get_index(index)?;
        let TwoPhaseActivation::ActivatedAt(call) = data.activation_location() else {
            return None;
        };
        let target = data.borrowed_place();
        if issue != start
            || PlaceId::new(self.tcx, target) != loan.source.id
            || loan.issue != format!("{issue:?}")
        {
            return None;
        }
        // v.push(v.len()) also works through a parameter of type
        // &mut Vec<_>. Keep the referent as the subject of the loan
        // and the parameter name as the receiver in the expression.
        let receiver = match &target.projection[..] {
            [] => loan.source.name.clone(),
            [ProjectionElem::Deref]
                if matches!(
                    self.mir.local_decls[target.local].ty.kind(),
                    rustc_middle::ty::Ref(_, _, rustc_hir::Mutability::Mut)
                ) =>
            {
                self.named(Place::from(target.local))?.name
            }
            _ => return None,
        };
        let method = self.activation_method(issue, call)?;
        let same = self.continuous(index, call);
        if !same
            && (target.as_local().is_some()
                || !self.independent_slot(target.local)
                || loan.region != data.region().as_u32()
                || !self.live_since(issue, None, loan.region, call))
        {
            return None;
        }
        let TerminatorKind::Call { args, .. } = self.term(call)? else {
            return None;
        };
        let supplies = |at, slot: Place<'tcx>| {
            self.consumer(at, slot) == Some(call)
                && args
                    .iter()
                    .skip(1)
                    .any(|x| matches!(x.node,Operand::Move(q)|Operand::Copy(q) if q==slot))
        };
        let mut at = start;
        let mut replaced = None;
        for _ in 1..self.straight(start, call)? {
            at = self.next.get(&at)?[0];
            let Some((slot, value)) = self.assignment(at) else {
                continue;
            };
            if slot.as_local() == Some(target.local) {
                if same
                    || !self.raw.killed.contains(&(index as u32, loc(at)))
                    || replaced.replace(at).is_some()
                {
                    return None;
                }
                continue;
            }
            if let Rvalue::Use(Operand::Copy(q)) = value {
                if same
                    && q.local == target.local
                    && q.projection.starts_with(&target.projection[..])
                    && q.projection[target.projection.len()..]
                        .iter()
                        .all(|a| matches!(a, ProjectionElem::Field(..)))
                    && supplies(at, *slot)
                {
                    let name = self.named(*q)?.name;
                    return Some(ArgumentRead {
                        method: method.method,
                        expression: name,
                        source: ArgumentSource::Field,
                        read: at,
                        active: call,
                    });
                }
            }
            if !matches!(value,Rvalue::Ref(_,BorrowKind::Shared,q) if *q==target) {
                continue;
            }
            let read = self.consumer(at, *slot)?;
            let inner = self.activation_method(at, read)?;
            let TerminatorKind::Call {
                args: inputs,
                destination,
                target: Some(_),
                ..
            } = self.term(read)?
            else {
                return None;
            };
            if !supplies(read, *destination) || self.straight(read, call).is_none() {
                return None;
            }
            let name = if inputs.len() == 1 {
                format!("{receiver}.{}()", inner.method)
            } else {
                format!("{receiver}.{}(…)", inner.method)
            };
            let source = if same {
                ArgumentSource::Receiver
            } else {
                // The outer call still moves the saved temporary.
                // Require a definite write into the holder before
                // the read, even when its new origin is a parameter.
                let replacement = replaced?;
                if self.unique_reference(target.local, at) != Some(replacement) {
                    return None;
                }
                let owners = self.unique_reference(target.local, start).and_then(|old| {
                    let mut path = vec![old];
                    let a = self.stored_borrow(old, &mut path)?;
                    path.push(replacement);
                    let b = self.stored_borrow(replacement, &mut path)?;
                    (a.id.projection.is_empty()
                        && b.id.projection.is_empty()
                        && a.id.local != b.id.local
                        && a.name != b.name)
                        .then_some((a, b, path))
                });
                ArgumentSource::Reassigned {
                    slot: receiver,
                    replacement,
                    reborrow: at,
                    owners,
                }
            };
            return Some(ArgumentRead {
                method: method.method,
                expression: name,
                source,
                read,
                active: call,
            });
        }
        None
    }

    // The first operand must be the reference created at reservation.
    // A small scalar literal can distinguish repeated calls.
    // An inline predicate runs after activation. Reading its receiver
    // inside the closure would extend a capture through the call. The
    // usual reservation text is appropriate while evaluating arguments,
    // but fails to explain the predicate's stricter permission.
    pub(super) fn active_callback(
        &self,
        at: Location,
        exact: Place<'tcx>,
        rows: &marks::Rows,
        interval: (usize, usize),
    ) -> Option<Callback> {
        use crate::row_space::RowOf;
        let TerminatorKind::Call { func, args, .. } = self.term(at)? else { return None; };
        let (id, _) = func.const_fn_def()?;
        let adt = exact.ty(self.mir, self.tcx).ty.ty_adt_def()?;
        // A method of the standard library runs a closure it takes as a
        // parameter of its own (`retain`). One of the type's parameter
        // (`Vec::push` of a closure) or of a user's method can be kept.
        if adt.did().is_local() || self.tcx.trait_of_assoc(id).is_some()
            || !matches!(self.tcx.crate_name(id.krate).as_str(), "core" | "alloc" | "std") {
            return None;
        }
        let inputs = self.tcx.fn_sig(id).instantiate_identity().skip_norm_wip().skip_binder().inputs();
        let own = self.tcx.generics_of(id).parent_count;
        let mut closures = args.iter().zip(inputs).skip(1).filter(|(arg, input)| {
            matches!(input.kind(), ty::Param(p) if p.index as usize >= own)
                && matches!(arg.node.ty(self.mir, self.tcx).kind(), ty::Closure(..))
        });
        let (Some((predicate, param)), None) = (closures.next(), closures.next()) else { return None; };
        // One that can be kept for later (`extract_if`, `pre_exec`) is part of
        // the result's type, or has a bound on how long it lives.
        let output = self.tcx.fn_sig(id).instantiate_identity().skip_norm_wip().skip_binder().output();
        let of = |ty: Ty<'tcx>| ty.walk().any(|part| part.as_type() == Some(*param));
        let kept = of(output) || self.tcx.predicates_of(id).predicates.iter().any(|(clause, _)|
            matches!(clause.kind().skip_binder(), ty::ClauseKind::TypeOutlives(ty::OutlivesPredicate(t, _)) if of(t)));
        let ty::Closure(def, _) = *predicate.node.ty(self.mir,self.tcx).kind() else {return None};
        let def = def.as_local()?;
        let body = self.tcx.hir_maybe_body_owned_by(def)?.value.span;
        if body.from_expansion() || body.is_dummy()
            || !self.mir.source_info(at).span.contains(body) || !predicate.span.contains(body) {
            return None;
        }
        let first = rows.get(&self.tcx.row_of(body).0)?.0;
        let last = rows.get(&self.tcx.end_row_of(body).0)?.0;
        (first < last && (first,last) == interval).then_some(Callback {
            body:def.local_def_index.as_u32(), first, last, activation:at, kept,
        })
    }

    pub(super) fn activation_method(&self, issue: Location, at: Location) -> Option<ReceiverUse> {
        let TerminatorKind::Call { func, args, .. } = self.term(at)? else {
            return None;
        };
        let (id, _) = func.const_fn_def()?;
        let (receiver, _) = self.assignment(issue)?;
        if !self.tcx.opt_associated_item(id)?.is_method()
            || self.invocation(at, func)
            || self.mir[at.block]
                .terminator()
                .source_info
                .span
                .from_expansion()
            || !matches!(args.first()?.node,Operand::Move(q) if q==*receiver)
            || self.consumer(issue, *receiver) != Some(at)
        {
            return None;
        }
        let constant = if let [_, arg] = &args[..] {
            arg.node
                .constant()
                .filter(|c| c.const_.ty().is_integral() && !c.span.from_expansion())
                .and_then(|c| c.const_.try_to_scalar_int())
                .map(|bits| bits.to_bits_unchecked())
                .filter(|&n| n <= 127)
                .map(|n| n as u8)
        } else {
            None
        };
        Some(ReceiverUse {
            method: self.tcx.opt_item_name(id)?.to_string(),
            receiver: PlaceId::new(self.tcx, *receiver),
            constant,
        })
    }

    pub(super) fn passing(&self, op: &Operand<'tcx>) -> Option<Pass> {
        let ty = self
            .tcx
            .erase_and_anonymize_regions(op.ty(self.mir, self.tcx));
        match (
            op,
            self.tcx
                .type_is_copy_modulo_regions(self.mir.typing_env(self.tcx), ty),
        ) {
            (Operand::Move(_), false) => Some(Pass::Move),
            (Operand::Copy(_), true) => Some(Pass::Copy),
            (Operand::Move(_), true) => Some(Pass::ByValue),
            _ => None,
        }
    }

    // After the selected branch, a staging slot can have many incoming
    // definitions. Follow this occurrence forward through the merge,
    // never taking a predecessor from the other arm. Require a unique
    // normal continuation, a chain made only of reborrows, then an
    // intact _0 through Return. Do not infer this from the return type.
    pub(super) fn returned_chain(&self,at:Location)->Option<(BorrowUse,Vec<Location>)>{
        let (tmp,Rvalue::Ref(_,k,q))=self.assignment(at)? else{return None};
        if !matches!(&q.projection[..],[ProjectionElem::Deref]) ||
            !self.mir.local_decls[q.local].ty.is_ref(){return None}
        let holder=self.named(Place::from(q.local))?;
        let mut l=tmp.as_local()?;
        let mut route=vec![at];
        let mut steps=vec![];
        let mut cursor=at;
        let mut mutable=matches!(k,BorrowKind::Mut{kind:MutBorrowKind::Default});
        let mut seen=BTreeSet::new();
        while seen.insert(cursor){
            if l==RETURN_PLACE || self.exposed.contains(&l) || self.names.contains_key(&l) ||
                !self.mir.local_decls[l].ty.is_ref(){return None}
            let &[next]=self.next.get(&cursor)?.as_slice() else{return None};
            if !self.real_edge(cursor,next){return None}
            cursor=next;
            if matches!(self.term(cursor),Some(TerminatorKind::Goto{..})){continue}
            let s=self.mir[cursor.block].statements.get(cursor.statement_index)?;
            match &s.kind{
                StatementKind::StorageLive(x)|StatementKind::StorageDead(x) if *x!=l=>continue,
                StatementKind::Nop=>continue,
                _=>{}
            }
            let (dst,Rvalue::Ref(r,bk,base))=self.assignment(cursor)? else{return None};
            if base.local!=l || base.projection.as_slice()!=[ProjectionElem::Deref]{return None}
            let kind=match bk{
                BorrowKind::Shared=>{mutable=false;LoanKind::Shared},
                BorrowKind::Mut{kind:MutBorrowKind::Default} if mutable=>LoanKind::Mutable,
                _=>return None,
            };
            let ty::ReVar(vid)=r.kind() else{return None};
            let site=self.second_site(cursor,vid.as_u32())?;
            if mutable && site.index.is_none(){return None}
            l=dst.as_local()?;
            steps.push(site);
            route.push(cursor);
            if l==RETURN_PLACE{
                if !self.returns_intact(cursor){return None}
                return Some((BorrowUse::Returned{steps,holder,kind},route))
            }
        }
        None
    }

    pub(super) fn transfer(
        &self,
        at: Location,
        from: &Target,
        to: &Target,
        slot: Option<usize>,
        r: &Request,
    ) -> Option<(Fact, usize, Vec<Location>)> {
        let mut route = vec![at];
        if let Some((dest, rv)) = self.assignment(at) {
            if let Rvalue::Ref(_, _, p) = rv {
                let loan = self.at_issue(at)?;
                if self.supplied(from, *p)? != loan.source {
                    return None;
                }
                if let Some(k) = loan.index {
                    if !matches!(
                        self.bwf
                            .borrow_set
                            .location_map()
                            .get_index(k)?
                            .1
                            .activation_location(),
                        TwoPhaseActivation::NotTwoPhase
                    ) {
                        return None;
                    }
                }
                if let Target::Call(goal) = to {
                    if let Some(fmt) = self.formatting(at, &loan).filter(|f| f.builder == *goal) {
                        route.extend([fmt.packed, fmt.reborrow, fmt.builder]);
                        return Some((
                            Fact::Borrow {
                                loan,
                                to: None,
                                formatting: Some(fmt),
                                usage: None,
                            },
                            0,
                            route,
                        ));
                    }
                }
                // A caller can stage &x and then pass a fresh &*tmp.
                // Keep the first issuance and the passed loan distinct.
                if let Target::Call(goal) = to {
                    if loan.receiver.is_none() {
                        if let Some((read, via, true)) = self.projected_use(*dest, at) {
                            let (passed, Rvalue::Ref(region, k, _)) = self.assignment(read)? else {
                                return None;
                            };
                            let ty::ReVar(vid) = region.kind() else {
                                return None;
                            };
                            let kind = match k {
                                BorrowKind::Shared => LoanKind::Shared,
                                BorrowKind::Mut {
                                    kind: MutBorrowKind::Default,
                                } if loan.kind == LoanKind::Mutable => LoanKind::Mutable,
                                _ => return None,
                            };
                            if self.consumer(read, *passed) != Some(*goal) {
                                return None;
                            }
                            let TerminatorKind::Call { func, args, .. } = self.term(*goal)? else {
                                return None;
                            };
                            let i = args.iter().position(|a| a.node.place() == Some(*passed))?;
                            let target @ Destination::Call { .. } =
                                self.call_input(*goal, func, i)?
                            else {
                                return None;
                            };
                            route.extend([read, *goal]);
                            let second = self.reborrow_site(r, read, vid.as_u32());
                            let usage = Some(BorrowUse::Argument {
                                second,
                                via,
                                passed: PlaceId::new(self.tcx, *passed),
                                kind,
                                region: vid.as_u32(),
                            });
                            return Some((
                                Fact::Borrow {
                                    loan,
                                    to: Some(target),
                                    usage,
                                    formatting: None,
                                },
                                i,
                                route,
                            ));
                        }
                    }
                }
                if *to==Target::Return && loan.receiver.is_none(){
                    if let Some((usage,path))=self.returned_chain(at){
                        if path.len()>2 || self.projected_use(*dest,at).is_none(){
                            return Some((Fact::Borrow{loan,to:Some(Destination::Return),formatting:None,usage:Some(usage)},0,path))
                        }
                    }
                }
                if *to == Target::Return && loan.receiver.is_none() {
                    if let Some((read, via, true)) = self.projected_use(*dest, at) {
                        if let Some((p, Rvalue::Ref(region, k, _))) = self.assignment(read) {
                            if p.as_local() == Some(RETURN_PLACE) {
                                let ty::ReVar(vid) = region.kind() else {
                                    return None;
                                };
                                let kind = match k {
                                    BorrowKind::Shared => LoanKind::Shared,
                                    BorrowKind::Mut {
                                        kind: MutBorrowKind::Default,
                                    } => LoanKind::Mutable,
                                    _ => return None,
                                };
                                route.push(read);
                                let second = self.reborrow_site(r, read, vid.as_u32());
                                let usage = Some(BorrowUse::Return {
                                    second,
                                    via,
                                    kind,
                                    region: vid.as_u32(),
                                });
                                let fact = Fact::Borrow {
                                    loan,
                                    to: Some(Destination::Return),
                                    usage,
                                    formatting: None,
                                };
                                return Some((fact, 0, route));
                            }
                        }
                    }
                }
                let target = if loan.receiver.is_some() && self.place_matches(to, *dest) {
                    None
                } else {
                    let target = self.deliver(
                        &mut route,
                        *dest,
                        to,
                        vec![],
                        self.category(dest.ty(self.mir, self.tcx).ty),
                    )?;
                    if !matches!(
                        target,
                        Destination::Invocation { .. }
                            | Destination::Capture { .. }
                            | Destination::Call { .. }
                            | Destination::Return
                            | Destination::Place(_)
                    ) {
                        return None;
                    }
                    Some(target)
                };
                let usage = if matches!(target, Some(Destination::Call { argument: 1, .. })) {
                    self.operator(at).and_then(|(selection, recipient, _)| {
                        (selection.operation == ProjectionCall::Index
                            && *to == Target::Call(selection.call)
                            && recipient.id.local != RETURN_PLACE
                            && recipient.id.projection.is_empty())
                        .then_some(BorrowUse::Index(IndexPurpose {
                            selection,
                            recipient,
                        }))
                    })
                } else {
                    None
                };
                return Some((
                    Fact::Borrow {
                        loan,
                        to: target,
                        formatting: None,
                        usage,
                    },
                    0,
                    route,
                ));
            }
            let (op, i, destination) = match rv {
                Rvalue::Use(o) => {
                    let target = self.deliver(
                        &mut route,
                        *dest,
                        to,
                        vec![],
                        self.category(o.ty(self.mir, self.tcx)),
                    )?;
                    (o, 0, target)
                }
                Rvalue::Aggregate(kind, ops) => {
                    let mut matches = ops.iter().enumerate().filter(|(i, o)| {
                        slot.is_none_or(|n| n == *i)
                            && o.place().is_some_and(|p| self.supplied(from, p).is_some())
                    });
                    let (i, o) = matches.next()?;
                    if matches.next().is_some() {
                        return None;
                    }
                    let target = if matches!(&**kind, AggregateKind::Closure(..)) {
                        self.capture_destination(&mut route, *dest, kind, i, to)?
                    } else {
                        self.deliver(
                            &mut route,
                            *dest,
                            to,
                            vec![self.component(kind, i, ops.len())?],
                            self.category(o.ty(self.mir, self.tcx)),
                        )?
                    };
                    (o, i, target)
                }
                _ => return None,
            };
            if slot.is_some_and(|s| s != i) {
                return None;
            }
            let p = op.place()?;
            let source = if let Some(s) = self.supplied(from, p)
                .or_else(|| self.literal_member(at, from, p)) {
                s
            } else {
                let (iter, s, call) = self.item(at, p)?;
                if *from != Target::Place(PlaceId::local(iter)) {
                    return None;
                }
                route.insert(0, call);
                s
            };
            return Some((self.classify(op, source, destination, i)?, i, route));
        }
        let TerminatorKind::Call {
            func,
            args,
            destination,
            target,
            ..
        } = self.term(at)?
        else {
            return None;
        };
        let callee = self.callee(at, func)?;
        if *from == Target::Call(at)
            && matches!(r.domain.witness,MarkWitness::Edge(a,z) if a==at && Some(z.block)==*target && z.statement_index==0)
        {
            if let Some((dest, via, route)) = self.extract(at, *destination, to) {
                return Some((Fact::Result { callee, dest, via }, 0, route));
            }
            let first = target.as_ref()?.start_location();
            let (dest, reborrow) = if let Some((p, rv)) =
                self.assignment(first).filter(|(p, rv)| {
                    self.place_matches(to, *p) && self.from_result(first, rv) == Some(at)
                }) {
                route.push(first);
                (self.receiving_place(*p)?, matches!(rv, Rvalue::Ref(..)))
            } else {
                let received = self.deliver(
                    &mut route,
                    *destination,
                    to,
                    vec![],
                    self.category(destination.ty(self.mir, self.tcx).ty),
                )?;
                let result = match received {
                    Destination::Return => self.receiving_place(Place::from(RETURN_PLACE))?,
                    Destination::Place(d) => d,
                    Destination::Call {
                        callee: receiver,
                        argument,
                        ..
                    } if route.len() == 2 => {
                        let TerminatorKind::Call { args, .. } = self.term(route[1])? else {
                            return None;
                        };
                        let op = &args.get(argument - 1)?.node;
                        let mode = RelayMode::Direct(self.passing(op)?);
                        let fact = Fact::Relay {
                            mode,
                            callee,
                            receiver,
                            argument,
                            passed: PlaceId::new(self.tcx, *destination),
                        };
                        return Some((fact, 0, route));
                    }
                    _ => return None,
                };
                (result, false)
            };
            return Some((
                Fact::Result {
                    callee,
                    dest,
                    via: if reborrow {
                        ResultPath::Reborrow
                    } else {
                        self.result_movement(&route, *destination)
                            .unwrap_or(ResultPath::Whole)
                    },
                },
                0,
                route,
            ));
        }
        if *to != Target::Call(at) {
            return None;
        }
        let i = slot?;
        let op = &args.get(i)?.node;
        let p = op.place()?;
        let dest = self.call_input(at, func, i)?;
        Some((
            self.classify(op, self.supplied(from, p)?, dest, i)?,
            i,
            route,
        ))
    }
}

// A result arrow can distinguish the producing call by its operands.
// Example: for add(add(1, 2), 3) the drawn result belongs to the
// second call, with the first result in its argument slot 1. Require
// one uninterrupted, single-entry path from each producing call's
// normal edge. Never infer a dependency between input and output.
impl<'tcx> Compiler<'_, 'tcx> {
    pub(super) fn direct_result(
        &self,
        at: Location,
        slot: usize,
        op: &Operand<'tcx>,
    ) -> Option<(&Operand<'tcx>, Pass, ProducedArgument)> {
        let p = op.place()?;
        let &[call] = self.definitions.get(&p.as_local()?)?.as_slice() else {
            return None;
        };
        let TerminatorKind::Call {
            func,
            destination,
            target: Some(continuation),
            ..
        } = self.term(call)?
        else {
            return None;
        };
        if p != *destination || self.consumer(call, p) != Some(at) {
            return None;
        }
        let proof = ProducedArgument {
            call,
            normal: continuation.start_location(),
            temporary: PlaceId::new(self.tcx, p),
            argument: slot + 1,
        };
        Some((func, self.passing(op)?, proof))
    }

    fn input_result(
        &self,
        at: Location,
        slot: usize,
        op: &Operand<'tcx>,
    ) -> Option<(rustc_hir::def_id::DefId, String, Pass, ProducedArgument)> {
        let (func, how, proof) = self.direct_result(at, slot, op)?;
        let call = proof.call;
        if self.invocation(call, func) {
            return None;
        }
        let name = if self.mir[call.block]
            .terminator()
            .source_info
            .span
            .from_expansion()
        {
            match self.store_origin(call)? {
                StoreOrigin::Formatted { .. } => "format!".to_owned(),
                StoreOrigin::Vector { .. } => "vec!".to_owned(),
                _ => return None,
            }
        } else {
            self.callee(call, func)?
        };
        Some((func.const_fn_def()?.0, name, how, proof))
    }

    fn inputs(&self, at: Location, spoken: &BTreeSet<Location>) -> Option<ResultPath> {
        let TerminatorKind::Call { func, args, .. } = self.term(at)? else {
            return None;
        };
        if self.invocation(at, func)
            || self.mir[at.block]
                .terminator()
                .source_info
                .span
                .from_expansion()
        {
            return None;
        }
        let mut inputs = args
            .iter()
            .enumerate()
            .filter_map(|(i, arg)| self.input_result(at, i, &arg.node))
            .filter(|(_, _, _, p)| !spoken.contains(&p.call));
        let (def, producer, how, first) = inputs.next()?;
        let second = if let Some((other, callee, mode, arg)) = inputs.next() {
            if def != other
                || callee != producer
                || mode != how
                || arg.call == first.call
                || inputs.next().is_some()
                || self.straight(first.call, arg.call).is_none()
            {
                return None;
            }
            Some(arg)
        } else {
            None
        };
        Some(ResultPath::WithInputs {
            producer,
            how,
            first,
            second,
        })
    }

    pub(super) fn result_inputs(&self, proofs: &mut [Proven]) {
        // A transfer with its own arrow wins over the detail on
        // another call's result. Never synthesize another arrow.
        let spoken: BTreeSet<_> = proofs
            .iter()
            .filter_map(|p| match (&p.fact, &p.domain.witness) {
                (Fact::Result { .. } | Fact::Relay { .. }, MarkWitness::Edge(at, _)) => Some(*at),
                _ => None,
            })
            .collect();
        for p in proofs {
            let Fact::Result {
                dest,
                via: via @ ResultPath::Whole,
                ..
            } = &mut p.fact
            else {
                continue;
            };
            let MarkWitness::Edge(at, _) = p.domain.witness else {
                continue;
            };
            if !matches!(p.domain.mark, MarkRef::Arrow(_))
                || p.route != [at]
                || !dest.id.projection.is_empty()
                || !dest.components.is_empty()
                || dest.id.local == RETURN_PLACE
            {
                continue;
            }
            if let Some(inputs @ ResultPath::WithInputs { .. }) = self.inputs(at, &spoken) {
                *via = inputs;
                if let ResultPath::WithInputs { first, second, .. } = via {
                    let mut evidence = String::new();
                    for item in std::iter::once(&*first).chain(second.iter()) {
                        let call = item.call;
                        evidence.push_str(&format!(
                            "{call:?} {} → ",
                            self.raw.mir.steps[&loc(call)].stmt
                        ));
                    }
                    p.evidence.insert_str(0, &evidence);
                }
            }
        }
    }
}

impl Compiler<'_, '_> {
    // A visible call result may live in a nameless temporary. Only
    // identify it as a formatting argument when the normal successor
    // immediately borrows that exact destination. The remaining
    // tuple, field and builder must pass the usual formatting proof.
    pub(super) fn formatted_temporary(
        &self,
        after: Location,
        dest: &Named,
    ) -> Option<(Location, Loan, FormatUse)> {
        let (issue, loan) = self.lent_result(after, dest)?;
        let formatting = self.formatting(issue, &loan)?;
        Some((issue, loan, formatting))
    }
    pub(super) fn lent_result(&self, after: Location, dest: &Named) -> Option<(Location, Loan)> {
        let l = dest.id.local;
        let statement_index=self.mir[after.block].statements.iter().position(|s|
            !matches!(s.kind,StatementKind::StorageDead(k)|StatementKind::StorageLive(k) if k!=l))?;
        let issue = Location {
            block: after.block,
            statement_index,
        };
        let (holder, Rvalue::Ref(region, BorrowKind::Shared, source)) = self.assignment(issue)?
        else {
            return None;
        };
        if source.as_local() != Some(l)
            || self.named(*source).is_some()
            || self.named(*holder).is_some()
        {
            return None;
        }
        let ty::ReVar(vid) = region.kind() else {
            return None;
        };
        let k = *self.issues.get(&issue)?;
        let (&at, bd) = self.bwf.borrow_set.location_map().get_index(k)?;
        if at != issue
            || bd.borrowed_place() != *source
            || bd.assigned_place() != *holder
            || bd.region() != vid
            || !self.raw.issued.contains(&(k as u32, loc(issue)))
        {
            return None;
        }
        let loan = Loan {
            reborrow_through:None,
            needs_mut: None,
            via: None,
            issue: format!("{issue:?}"),
            source: dest.clone(),
            kind: LoanKind::Shared,
            index: Some(k),
            region: vid.as_u32(),
            receiver: None,
        };
        Some((issue, loan))
    }
    pub(super) fn temporary_result(
        &self,
        call: Location,
        l: Local,
    ) -> Option<(Named, String, Location)> {
        let TerminatorKind::Call {
            func,
            destination,
            target: Some(bb),
            ..
        } = self.term(call)?
        else {
            return None;
        };
        if destination.as_local() != Some(l)
            || l.index() <= self.mir.arg_count
            || self.mir.local_decls[l].is_user_variable()
            || self.raw.mir.names.contains_key(&l.as_u32())
            || self.mir[call.block]
                .terminator()
                .source_info
                .span
                .from_expansion()
            || self.definitions.get(&l)?.as_slice() != [call]
            || !self.only_return(call, bb.start_location())
        {
            return None;
        }
        let dest = Named {
            components: vec![],
            id: PlaceId::local(l),
            name: "this temporary".into(),
            ty: self.category(destination.ty(self.mir, self.tcx).ty),
        };
        Some((dest, self.callee(call, func)?, bb.start_location()))
    }
}

// A function icon can identify a handoff even when there is no
// arrow for a nested result. Only state arguments this call takes,
// or its result passed directly to a compiler-generated operation.
impl Compiler<'_, '_> {
    pub(super) fn result_calls(proofs: &[Proven]) -> BTreeSet<Location> {
        let mut spoken = BTreeSet::new();
        for p in proofs {
            if matches!(p.fact, Fact::Result { .. } | Fact::Relay { .. }) {
                if let MarkWitness::Edge(call, _) = p.domain.witness {
                    spoken.insert(call);
                }
            }
            if let Fact::Result {
                via: ResultPath::WithInputs { first, second, .. },
                ..
            } = &p.fact
            {
                spoken.insert(first.call);
                spoken.extend(second.iter().map(|x| x.call));
            }
            if matches!(
                p.fact,
                Fact::Store {
                    origin: Some(StoreOrigin::Formatted { .. } | StoreOrigin::Vector { .. }),
                    ..
                }
            ) {
                spoken.extend(p.delivery());
            }
        }
        spoken
    }

    // Fn traits have a separate receiver and arguments tuple. Tie
    // the first ABI operand to the exact local named by the HIR call.
    // This does not authorize interpreting the tuple as a user input.
    fn written_invocation(&self, at: Location, name: &str) -> Option<()> {
        use rustc_hir::{def::Res, ExprKind};
        let fun = self.written_function(at)?;
        let ExprKind::Path(ref path) = fun.kind else { return None };
        let owner = self.mir.source.def_id().as_local()?;
        let Res::Local(binding) = self.tcx.typeck(owner).qpath_res(path, fun.hir_id) else {
            return None;
        };
        let TerminatorKind::Call { args, .. } = self.term(at)? else { return None };
        let [receiver, _] = args.as_ref() else { return None };
        let Operand::Move(tmp) = receiver.node else { return None };
        let &[start] = self.definitions.get(&tmp.as_local()?)?.as_slice() else { return None };
        let (dest, rv) = self.assignment(start)?;
        let place = match rv {
            Rvalue::Use(op) => op.place()?,
            Rvalue::Ref(_, _, q) => *q,
            _ => return None,
        };
        let local = place.as_local()?;
        let definition = self.mir.local_decls[local].source_info.span;
        (definition.contains(self.tcx.hir_span(binding))
            && *dest == tmp
            && self.consumer(start, tmp) == Some(at)
            && self.names.get(&local)?.as_str() == name
            && self.mir.source_info(start).span.source_equal(fun.span)
            && receiver.span.source_equal(fun.span)
            && self.tcx.sess.source_map().span_to_snippet(fun.span).ok()? == name)
            .then_some(())
    }

    fn protocol(&self, call: Location, callee: &str) -> Option<(Fact, Location, Location)> {
        use rustc_hir::LangItem;
        use rustc_span::DesugaringKind;
        let TerminatorKind::Call { func:producer, destination, .. } = self.term(call)? else {
            return None;
        };
        let next = self.consumer(call, *destination)?;
        let TerminatorKind::Call { func, args, .. } = self.term(next)? else {
            return None;
        };
        let [arg] = &args[..] else { return None };
        let (id, _) = func.const_fn_def()?;
        let span = self.mir[next.block].terminator().source_info.span;
        let (how, input) = if self.invocation(call, producer) {
            if !span.is_desugaring(DesugaringKind::QuestionMark)
                || !arg.span.source_equal(self.mir.source_info(call).span)
            {
                return None;
            }
            self.written_invocation(call, callee)?;
            let (_, how, input) = self.direct_result(next, 0, &arg.node)?;
            (how, input)
        } else {
            let (_, _, how, input) = self.input_result(next, 0, &arg.node)?;
            (how, input)
        };
        if input.call != call {
            return None;
        }
        let mode = if span.is_desugaring(DesugaringKind::ForLoop)
            && self.tcx.is_lang_item(id, LangItem::IntoIterIntoIter)
        {
            RelayMode::ForLoop(how)
        } else if span.is_desugaring(DesugaringKind::QuestionMark)
            && self.tcx.is_lang_item(id, LangItem::TryTraitBranch)
        {
            RelayMode::QuestionMark(how)
        } else {
            return None;
        };
        let fact = Fact::Relay {
            mode,
            callee: callee.to_owned(),
            receiver: self.callee(next, func)?,
            argument: 1,
            passed: input.temporary,
        };
        Some((fact, input.normal, next))
    }

    pub(super) fn call_boundary(
        &self,
        r: &Request,
        proofs: &mut Vec<Proven>,
        spoken: &mut BTreeSet<Location>,
    ) -> bool {
        let MarkRef::Operand(at) = r.domain.mark else {
            return false;
        };
        if r.domain.witness != MarkWitness::Point(Cut::At(at))
            || !self.reachable.contains(&at)
            || r.folded != [Cut::At(at)]
        {
            return false;
        }
        let Some(TerminatorKind::Call { func, args, .. }) = self.term(at) else {
            return false;
        };
        if self.mir.source_info(at).span.from_expansion() {
            return false;
        }
        let invocation = self.invocation(at, func);
        let Some(receiver) = self.callee(at, func) else {
            return false;
        };
        let before = proofs.len();
        // An invocation's result can feed ?, but the two ABI
        // operands never stand for the written closure arguments.
        let inputs = if invocation { &[][..] } else { &args[..] };
        for (i, arg) in inputs.iter().enumerate() {
            let Some((_, callee, how, item)) = self.input_result(at, i, &arg.node) else {
                continue;
            };
            let call = item.call;
            let Some(distance) = self.straight(call, at) else {
                continue;
            };
            if !spoken.insert(call) {
                continue;
            }
            let arm = self.branch(call);
            let mut domain = r.domain.clone();
            domain.witness = MarkWitness::Edge(call, item.normal);
            proofs.push(Proven {
                execution:Default::default(),
                node: r.node,
                domain,
                context: r.folded.clone(),
                route: vec![call, at],
                order: (self.next.len() - distance, 0, i),
                arm,
                cue: arm.and_then(|(a, b)| self.cue(a, b)),
                approach: None,
                last_read: None,
                contrast: None,
                both: None,
                expansion: None,
                capture: None,
                departure: None,
                fact: Fact::Relay {
                    mode: RelayMode::Direct(how),
                    callee,
                    receiver: receiver.clone(),
                    argument: i + 1,
                    passed: item.temporary,
                },
                evidence: format!(
                    "{call:?} {} → {at:?} {}",
                    self.raw.mir.steps[&loc(call)].stmt,
                    self.raw.mir.steps[&loc(at)].stmt
                ),
            });
        }
        if !spoken.contains(&at) {
            if let Some((fact, normal, next)) = self.protocol(at, &receiver) {
                let mut domain = r.domain.clone();
                domain.witness = MarkWitness::Edge(at, normal);
                let arm = self.branch(at);
                proofs.push(Proven {
                    execution:Default::default(),
                    node: r.node,
                    domain,
                    context: r.folded.clone(),
                    route: vec![at, next],
                    order: (self.next.len(), 1, 0),
                    arm,
                    cue: arm.and_then(|(a, b)| self.cue(a, b)),
                    approach: None,
                    last_read: None,
                    contrast: None,
                    both: None,
                    expansion: None,
                    capture: None,
                    departure: None,
                    fact,
                    evidence: format!(
                        "{at:?} {} → {next:?} {}",
                        self.raw.mir.steps[&loc(at)].stmt,
                        self.raw.mir.steps[&loc(next)].stmt
                    ),
                });
                spoken.insert(at);
            }
        }
        before != proofs.len()
    }
}

impl Compiler<'_, '_> {
    // A store to _0 is only the final delivery if every normal
    // continuation returns it intact. Disallow other writes, calls,
    // switches and loop back edges, even if _0 has a single definition.
    pub(super) fn returns_intact(&self, mut at: Location) -> bool {
        for _ in 0..self.next.len() {
            let [after] = self.next[&at].as_slice() else {
                return false;
            };
            at = *after;
            if let Some(stmt) = self.mir[at.block].statements.get(at.statement_index) {
                if !matches!(stmt.kind,StatementKind::StorageDead(l) if l!=RETURN_PLACE) {
                    return false;
                }
            } else {
                match self.mir[at.block].terminator().kind {
                    TerminatorKind::Return => return true,
                    TerminatorKind::Drop { place, .. } if place.local != RETURN_PLACE => {}
                    TerminatorKind::Goto { .. } => {}
                    _ => return false,
                }
            }
        }
        false
    }

    pub(super) fn return_operand(
        &self,
        at: Location,
        slot: Option<usize>,
    ) -> Option<(Fact, Vec<Location>, Option<Location>)> {
        if !self.reachable.contains(&at) || !self.returns_intact(at) {
            return None;
        }
        if let Some(TerminatorKind::Call {
            func,
            destination,
            target: Some(normal),
            ..
        }) = self.term(at)
        {
            if slot.is_some() || destination.as_local() != Some(RETURN_PLACE) {
                return None;
            }
            let dest = self.receiving_place(*destination)?;
            let (callee, via) = match self.store_origin(at) {
                Some(StoreOrigin::Formatted { .. }) => {
                    ("format!".to_owned(), ResultPath::FormattedReturn)
                }
                Some(StoreOrigin::Vector { .. }) => ("vec!".to_owned(), ResultPath::VectorReturn),
                _ if !self.mir[at.block]
                    .terminator()
                    .source_info
                    .span
                    .from_expansion() =>
                {
                    (self.callee(at, func)?, ResultPath::Whole)
                }
                _ => return None,
            };
            return Some((
                Fact::Result { dest, callee, via },
                vec![at],
                Some(normal.start_location()),
            ));
        }
        let (root, rv) = self.assignment(at)?;
        if root.as_local() != Some(RETURN_PLACE) {
            return None;
        }
        match rv {
            Rvalue::Aggregate(kind, ops) => {
                let i = slot?;
                let input = ops.iter().nth(i)?;
                if !self.primitive_constant(input) {
                    return None;
                }
                let part = self.component(kind, i, ops.len())?;
                let Destination::Place(dest) =
                    self.assembled(&Target::Return, *root, &[part], Category::Value)?
                else {
                    return None;
                };
                Some((Fact::Constant { dest, operand: i }, vec![at], None))
            }
            Rvalue::Cast(CastKind::IntToInt, op, target)
                if slot.is_none()
                    && target.is_integral()
                    && op.ty(self.mir, self.tcx).is_integral() =>
            {
                let (_, callee, _, arg) = self.input_result(at, 0, op)?;
                let via = ResultPath::IntegerCast {
                    source: arg.temporary,
                    ty: target.to_string(),
                };
                let dest = self.receiving_place(*root)?;
                Some((
                    Fact::Result { dest, callee, via },
                    vec![arg.call, at],
                    Some(arg.normal),
                ))
            }
            _ => None,
        }
    }
}

impl Compiler<'_, '_> {
    // Some marks carry both reference formations. Preserve the
    // secondary cut separately, even for a shared reborrow elided
    // from the BorrowSet. A route alone is not a second mark token.
    fn reborrow_site(&self, r: &Request, at: Location, region: u32) -> Option<ReborrowSite> {
        if !r.folded.contains(&Cut::At(at)) {
            return None;
        }
        self.second_site(at, region)
    }
    pub(super) fn second_site(&self, at: Location, region: u32) -> Option<ReborrowSite> {
        if !self.reachable.contains(&at) {
            return None;
        }
        let index = self.issues.get(&at).copied();
        if let Some(i) = index {
            let (site, data) = self.bwf.borrow_set.location_map().get_index(i)?;
            if !self.raw.issued.contains(&(i as u32, loc(at)))
                || *site != at
                || data.region().as_u32() != region
            {
                return None;
            }
        }
        Some(ReborrowSite { at, index })
    }
}

impl Compiler<'_, '_> {
    // A call marker can have both an input and an output even if
    // the call has no separate function icon. Require its actual
    // target, a proved delivery to it here, and no later sample
    // on the marker. A dedicated result arrow or icon wins first.
    pub(super) fn protocol_outputs(
        &self,
        requests: &[Request],
        proofs: &mut Vec<Proven>,
        spoken: &mut BTreeSet<Location>,
    ) {
        let calls: BTreeSet<_> = requests
            .iter()
            .filter_map(|r| match r.question {
                Question::Transfer {
                    call_marker: true,
                    to: Target::Call(call),
                    ..
                } => Some((r.node, call)),
                _ => None,
            })
            .collect();
        if calls.is_empty() {
            return;
        }
        let mut rows = BTreeMap::<_, Vec<_>>::new();
        let mut extra = vec![];
        for p in proofs.iter() {
            rows.entry(p.node).or_default().push(p);
        }
        for (node, call) in calls {
            if spoken.contains(&call) {
                continue;
            }
            let Some(inputs) = rows.get(&node) else {
                continue;
            };
            let Some(TerminatorKind::Call { func, .. }) = self.term(call) else {
                continue;
            };
            if self.invocation(call, func)
                || self.mir[call.block]
                    .terminator()
                    .source_info
                    .span
                    .from_expansion()
            {
                continue;
            }
            let Some(callee) = self.callee(call, func) else {
                continue;
            };
            let Some((fact, normal, next)) = self.protocol(call, &callee) else {
                continue;
            };
            let arm = self.branch(call);
            let first = inputs[0];
            if !inputs.iter().all(|p| {
                p.arm == arm
                    && p.delivery() == Some(call)
                    && matches!(p.domain.mark, MarkRef::Arrow(_))
                    && p.context == first.context
                    && p.context
                        .iter()
                        .all(|&c| self.run(origin(c), call).is_some())
                    && matches!(
                        p.fact,
                        Fact::Relay { .. }
                            | Fact::Borrow {
                                to: Some(Destination::Call { .. }),
                                ..
                            }
                            | Fact::Move {
                                to: Destination::Call { .. },
                                ..
                            }
                            | Fact::Copy {
                                to: Destination::Call { .. },
                                ..
                            }
                    )
            }) {
                continue;
            }
            let mut domain = first.domain.clone();
            domain.mark = MarkRef::Operand(call);
            domain.witness = MarkWitness::Edge(call, normal);
            let mut context = first.context.clone();
            if !context.contains(&Cut::At(call)) {
                context.push(Cut::At(call));
            }
            extra.push(Proven {
                execution:Default::default(),
                node,
                domain,
                context,
                route: vec![call, next],
                order: (inputs.iter().map(|p| p.order.0).max().unwrap() + 1, 1, 0),
                arm,
                cue: arm.and_then(|(a, b)| self.cue(a, b)),
                approach: None,
                last_read: None,
                contrast: None,
                both: None,
                expansion: None,
                capture: None,
                departure: None,
                fact,
                evidence: format!(
                    "{call:?} {} → {next:?} {}",
                    self.raw.mir.steps[&loc(call)].stmt,
                    self.raw.mir.steps[&loc(next)].stmt
                ),
            });
            spoken.insert(call);
        }
        proofs.extend(extra);
    }
}

impl Compiler<'_, '_> {
    // The same place can be lent twice, even to a single call. If
    // several loans end on one mark, distinguish the operand that
    // receives each loan, using its issue rather than the shared exit.
    pub(super) fn end_operands(&self, proofs: &mut [Proven]) {
        let mut counts = BTreeMap::new();
        let mut staged = BTreeMap::new();
        for p in proofs.iter() {
            if let Fact::Borrow {
                loan,
                to:
                    Some(Destination::Call {
                        argument, callee, ..
                    }),
                usage: Some(BorrowUse::Argument { .. }),
                ..
            } = &p.fact
            {
                if let (Some(index), [_, _, _]) = (loan.index, p.route.as_slice()) {
                    let arg = PreparedArgument {
                        callee: callee.clone(),
                        argument: *argument,
                        route: p.route.clone(),
                    };
                    let one = staged.entry(index).or_insert(Some(arg.clone()));
                    if one.as_ref() != Some(&arg) {
                        *one = None;
                    }
                }
            }
            if let Fact::End { loan, .. } = &p.fact {
                *counts.entry((p.node, loan.source.id.clone())).or_insert(0) += 1;
            }
        }
        for p in proofs {
            let Fact::End {
                loan,
                returning: Some(ret),
                operand,
                secondary: None,
                purpose: None,
                guard_end: None,
                link: None,
                possible: None,
            } = &mut p.fact
            else {
                continue;
            };
            let MarkWitness::Edge(call, _) = p.domain.witness else {
                continue;
            };
            if p.contrast.is_some()
                || p.capture.is_some()
                || loan.receiver.is_some()
                || counts[&(p.node, loan.source.id.clone())] < 2
            {
                continue;
            }
            let Some(k) = loan.index else { continue };
            let Some((&issue, _)) = self.bwf.borrow_set.location_map().get_index(k) else {
                continue;
            };
            let Some((tmp, Rvalue::Ref(..))) = self.assignment(issue) else {
                continue;
            };
            // This call can precede the exit. The argument
            // identifies the original loan, not a reason it ends.
            if let Some(Some(arg)) = staged.get(&k) {
                if arg.route[0] == issue
                    && self.run(arg.route[2], call).is_some()
                    && self.live_since(issue, loan.index, loan.region, arg.route[2])
                {
                    *operand = Some(EndOperand::Reborrow(arg.clone()));
                    continue;
                }
            }
            match ret {
                CallEnd::InMacro(_) => {
                    if let Some(f) = self
                        .formatting(issue, loan)
                        .filter(|f| self.run(f.builder, call).is_some())
                    {
                        *operand = Some(EndOperand::Formatting(f));
                    }
                }
                CallEnd::Named(_) if self.consumer(issue, *tmp) == Some(call) => {
                    let Some(TerminatorKind::Call { func, args, .. }) = self.term(call) else {
                        continue;
                    };
                    let Some(i) = args.iter().position(|a| a.node.place() == Some(*tmp)) else {
                        continue;
                    };
                    if let Some(Destination::Call { argument, .. }) = self.call_input(call, func, i)
                    {
                        *operand = Some(EndOperand::Parameter(argument));
                    }
                }
                _ => {}
            }
        }
    }
}

// A shared end can carry several indistinguishable loans. Recover
// the field or element for which each reference was prepared. Reuse
// only a completed handoff with the matching Ref operand, not a
// reservation or a candidate for a later conditional assignment.
impl Compiler<'_, '_> {
    pub(super) fn field_recipients(&self, facts: &mut [Proven]) {
        let mut counts = BTreeMap::new();
        let mut inputs = BTreeMap::<_, Vec<_>>::new();
        for p in facts.iter() {
            match &p.fact {
                Fact::End { loan, .. } => {
                    *counts.entry((p.node, loan.source.id.clone())).or_insert(0) += 1
                }
                Fact::Handoff { delivery: d }
                    if !d.source_side
                        && d.selection.is_empty()
                        && d.binding_read.is_none()
                        && d.parcel.is_none() =>
                {
                    let Recipient::Binding { dest, .. } = &d.destination else {
                        continue;
                    };
                    if dest.id.projection.is_empty() || dest.ty != Category::SharedRef {
                        continue;
                    }
                    let ItemOrigin::Borrow {
                        source,
                        kind: LoanKind::Shared,
                        issue,
                        ..
                    } = &d.origin
                    else {
                        continue;
                    };
                    let (Some(&first), Some(&last)) = (p.route.first(), p.route.last()) else {
                        continue;
                    };
                    if first != *issue {
                        if p.route.get(1) != Some(issue) {
                            continue;
                        }
                        let Some((tmp, Rvalue::Ref(_, BorrowKind::Shared, base))) =
                            self.assignment(first)
                        else {
                            continue;
                        };
                        let Some((_, Rvalue::Ref(_, BorrowKind::Shared, via))) =
                            self.assignment(*issue)
                        else {
                            continue;
                        };
                        if *via != self.tcx.mk_place_deref(*tmp)
                            || PlaceId::new(self.tcx, *base) != source.id
                            || first.successor_within_block() != *issue
                            || self.prior(*tmp, *issue) != Some(first)
                        {
                            continue;
                        }
                    }
                    if self.run(first, last).is_none() {
                        continue;
                    }
                    inputs.entry(format!("{first:?}")).or_default().push((
                        source.id.clone(),
                        dest.clone(),
                        p.route.clone(),
                    ));
                }
                _ => (),
            }
        }
        for p in facts {
            let Fact::End {
                loan,
                operand,
                link: None,
                possible: None,
                guard_end: None,
                purpose: None,
                secondary,
                ..
            } = &mut p.fact
            else {
                continue;
            };
            if operand.is_some()
                || loan.kind != LoanKind::Shared
                || loan.receiver.is_some()
                || loan.via.is_some()
                || p.both.is_some()
                || p.contrast.is_some()
                || secondary.as_ref().is_some_and(|s| s.prepared.is_some())
                || counts[&(p.node, loan.source.id.clone())] < 2
            {
                continue;
            }
            let MarkWitness::Edge(at, to) = p.domain.witness else {
                continue;
            };
            let Some(group) = inputs.get(&loan.issue) else {
                continue;
            };
            let Some((source, dest, route)) = group.first() else {
                continue;
            };
            if *source != loan.source.id
                || group.iter().any(|(_, d, _)| d.id != dest.id)
                || self.run(*route.last().unwrap(), at).is_none()
                || !self.ends(route[0], loan, at, to)
            {
                continue;
            }
            *operand = Some(EndOperand::Component {
                dest: dest.clone(),
                route: route.clone(),
            });
            // A more specific identity must never evict an end.
            let (long, short) = templates::render(p);
            if long.split_whitespace().count() > 25 || short.split_whitespace().count() > 25 {
                if let Fact::End { operand, .. } = &mut p.fact {
                    *operand = None
                }
            } else {
                p.evidence.push_str(&format!(
                    "; reference prepared for {:?} along {route:?}",
                    dest.id
                ));
            }
        }
    }
}

impl Compiler<'_, '_>{
    // The ABI argument and a binding in its pattern are distinct
    // places. State receipt once, and test the last direct *slot*
    // access independently of any loans the fields still carry.
    pub(super) fn patterned_inputs(&mut self,rows:&mut [Proven]){
        let mut first=BTreeMap::new();
        for (i,r) in rows.iter_mut().enumerate(){
            let Fact::Parameter{part:Some(part),..}=&mut r.fact else{continue};
            let MarkWitness::Point(Cut::At(at))=r.domain.witness else{continue};
            let l=part.source.local;
            let ty=self.mir.local_decls[l].ty;
            first.entry(l).and_modify(|v:&mut (usize,usize)|*v=(*v).min((at.statement_index,i))).or_insert((at.statement_index,i));
            if !ty.is_ref() || self.definitions.contains_key(&l){continue}
            self.live.seek_after_primary_effect(at);
            if !self.live.get().contains(l){continue}
            let next=at.successor_within_block();
            self.live.seek_after_primary_effect(next);
            part.last_input=!self.live.get().contains(l);
        }
        for (l,(_,i)) in first{
            if let Fact::Parameter{part:Some(field),..}=&mut rows[i].fact{
                field.arrival=Some(self.category(self.mir.local_decls[l].ty));
            }
        }
    }
}

impl Compiler<'_, '_>{
    // The borrow introduced by a parameter pattern can end on
    // the same edge as a later reborrow of the holder. Require both
    // NLL cuts, even where rustc omitted either BorrowIndex.
    pub(super) fn input_ends(&self,rows:&mut [Proven]){
        let mut seen=BTreeSet::new();
        for r in rows{
            let (h,at,to)=match (&r.fact,&r.domain.witness){
                (Fact::LastUse{holder,..},MarkWitness::Point(Cut::At(at)))=>{
                    let Some(&[to])=self.next.get(at).map(Vec::as_slice) else{continue};
                    (holder,*at,to)
                }
                (Fact::End{loan,..},MarkWitness::Edge(at,to))=>{
                    let h=loan.reborrow_through.as_ref().unwrap_or(&loan.source);
                    (h,*at,*to)
                }
                _=>continue,
            };
            if !h.id.projection.is_empty() || h.ty!=Category::SharedRef ||
                !self.real_edge(at,to) || self.mir[to.block].is_cleanup{continue}
            let Some(&[issue])=self.definitions.get(&h.id.local).map(Vec::as_slice) else{continue};
            let Some((slot,rv))=self.assignment(issue) else{continue};
            let Rvalue::Ref(region,BorrowKind::Shared,q)=rv else{continue};
            let ty::ReVar(vid)=region.kind() else{continue};
            if slot.as_local()!=Some(h.id.local) || self.pattern(issue,h,rv).is_none() ||
                self.bwf.borrow_set.location_map().contains_key(&issue) ||
                !self.live_since(issue,None,vid.as_u32(),at) ||
                !self.raw.regions.get(&vid.as_u32()).is_some_and(|pts|pts.contains(&loc(at)) && !pts.contains(&loc(to))) ||
                seen.contains(&(issue,at,to)){continue}
            r.execution.input_end=Some((format!("{issue:?}"),format!("{at:?}"),format!("{to:?}"),
                PlaceId::new(self.tcx,*q),h.id.clone(),vid.as_u32(),h.name.clone()));
            let (e,b)=templates::render(r);
            if e.split_whitespace().count()>25 || b.split_whitespace().count()>25{r.execution.input_end=None;continue}
            r.evidence.push_str(&format!(" | {issue:?} {vid:?} ends at {at:?}->{to:?}"));
            seen.insert((issue,at,to));
        }
    }
}
