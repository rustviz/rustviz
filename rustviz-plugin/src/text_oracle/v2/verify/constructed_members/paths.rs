//! The use is the identity of an input. Work backwards from the exact
//! slot proved at a receipt. Only a move on the same normal run can
//! supply an enclosing value. In particular, a '?' or a second visit to
//! the construction cannot be skipped over by looking up a local number.
use super::*;
mod calls;
mod element;
mod replacement;
mod routes;
mod temporary;
pub(in super::super::super) use calls::{Input, Product};
use rustc_middle::ty::TypeVisitableExt;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(in super::super::super) enum Source {
    Constructor(String),
    StringCall(String),
    CloneCall(String),
    EmptyVector,
    Tuple(usize),
    Absent,
    Variant(String),
}

#[derive(Debug)]
pub(in super::super::super) struct Step {
    pub source: Source,
    pub into: Vec<Component>,
    made: Location,
    slot: PlaceId,
    read: Location,
    operand: usize,
    distance: (usize, usize),
}

#[derive(Debug)]
pub(in super::super::super) struct Members {
    pub home: Home,
    pub moves: Vec<Step>,
}

#[derive(Debug)]
pub(in super::super::super) enum Home {
    Binding(String),
    TemporaryTuple,
    TemporaryVector,
    TemporaryVariant(String),
    InitialVector { number: usize, callee: String },
    Vector { only_input: bool },
    Argument,
}

impl Members {
    fn finish(mut self, at: Location) -> Option<(Detail, String)> {
        if self.moves.is_empty() {
            return None;
        }
        // Sort by the move, not the creation. An earlier tuple can
        // enter its outer product only after the other inputs exist.
        // For moves in one instruction, present the inputs in their
        // evaluation order, keeping the actual declaration slots.
        self.moves.sort_by_key(|m| std::cmp::Reverse(m.distance));
        let mut evidence = String::new();
        for m in &self.moves {
            evidence.push_str(&format!(
                "{:?} {:?} {:?} -> {:?}[operand {}] via {:?} to {:?} at {at:?} | ",
                m.made, m.slot, m.source, m.read, m.operand, m.into, self.home
            ));
        }
        Some((Detail::Members(self), evidence))
    }
}

impl<'tcx> Compiler<'_, 'tcx> {
    // Read the spelling only after rustc has supplied the particular
    // constant operand. Never use a source snippet to match two moves.
    fn member_literal(&self, op: &Operand<'tcx>, at: Location) -> Option<String> {
        use rustc_lexer::{tokenize, FrontmatterAllowed, LiteralKind, TokenKind};
        let Operand::Constant(c) = op else {
            return None;
        };
        let span = self.mir.source_info(at).span;
        if c.span.is_dummy() || c.span.from_expansion() || !span.contains(c.span) {
            return None;
        }
        let text = self.tcx.sess.source_map().span_to_snippet(c.span).ok()?;
        if text.len() > 48 || text.chars().any(char::is_control) {
            return None;
        }
        let kind = {
            let mut tokens = tokenize(&text, FrontmatterAllowed::No);
            let TokenKind::Literal { kind, .. } = tokens.next()?.kind else {
                return None;
            };
            if tokens.next().is_some() {
                return None;
            }
            kind
        };
        match (kind, c.const_.ty().kind()) {
            (LiteralKind::Int { .. }, ty::Uint(_) | ty::Int(_))
            | (LiteralKind::Char { terminated: true }, ty::Char) => (),
            (
                LiteralKind::Str { terminated: true } | LiteralKind::RawStr { n_hashes: Some(_) },
                ty::Ref(_, t, m),
            ) if t.is_str() && !m.is_mut() => (),
            _ => return None,
        }
        // A period and space inside a string would look like the
        // start of a new teaching sentence in each reading. Retain
        // the constructor and its slot without quoting that payload.
        if text
            .split('.')
            .skip(1)
            .any(|tail| tail.starts_with(char::is_whitespace))
        {
            return Some("…".to_owned());
        }
        Some(text)
    }

    // Only a shared reference produced here, optionally reborrowed
    // once. The reference is a constructor input, never its owner.
    fn fresh_reference(&self, op: &Operand<'tcx>, read: Location) -> Option<String> {
        let pointer = op.place()?;
        let at = self.prior(pointer, read)?;
        let (slot, Rvalue::Ref(_, BorrowKind::Shared, source)) = self.assignment(at)? else {
            return None;
        };
        if *slot != pointer
            || self.consumer(at, pointer) != Some(read)
            || self.mir.source_info(at).span.from_expansion()
        {
            return None;
        }
        self.run(at, read)?;
        let q = match source.projection[..] {
            [] => *source,
            [ProjectionElem::Deref] => {
                let base = Place::from(source.local);
                let origin = self.prior_value(base, at, true)?;
                let (ptr, Rvalue::Ref(_, BorrowKind::Shared, q)) = self.assignment(origin)? else {
                    return None;
                };
                if base != *ptr
                    || self.run(origin, at)? != 1
                    || self.mir.source_info(origin).span.from_expansion()
                {
                    return None;
                }
                *q
            }
            _ => return None,
        };
        q.as_local()?;
        Some(self.named(q)?.name)
    }

    fn written_constructor(&self, at: Location) -> Option<Source> {
        let (out, Rvalue::Aggregate(kind, ops)) = self.assignment(at)? else {
            return None;
        };
        let AggregateKind::Adt(id, v, _, _, active) = **kind else {
            return None;
        };
        let def = self.tcx.adt_def(id);
        let variant = def.variant(v);
        if out.ty(self.mir, self.tcx).ty.has_param()
            || self.mir.source_info(at).span.from_expansion()
        {
            return None;
        }
        if let Some(field) = active {
            // This is the field used to *initialize* the union. No
            // projection or read of a union field follows from it.
            if !def.is_union() || ops.len() != 1 {
                return None;
            }
            let name = self.tcx.item_name(id);
            let field = variant.fields.get(field)?.name;
            let literal = self.member_literal(ops.iter().next()?, at)?;
            return Some(Source::Constructor(format!(
                "{name} {{ {field}: {literal} }}"
            )));
        }
        if def.is_union() || variant.fields.len() != ops.len() {
            return None;
        }
        if ops.is_empty()
            && self
                .tcx
                .is_lang_item(variant.def_id, rustc_hir::LangItem::OptionNone)
        {
            return Some(Source::Absent);
        }
        let name = self.tcx.item_name(id);
        let label = if def.is_enum() {
            format!("{name}::{}", variant.name)
        } else {
            name.to_string()
        };
        match ops.len() {
            // Unit and zero-argument tuple constructors have different
            // spellings. A bare tuple constructor is the function item.
            0 => match variant.ctor?.0 {
                rustc_hir::def::CtorKind::Const => Some(Source::Constructor(label)),
                rustc_hir::def::CtorKind::Fn => Some(Source::Constructor(format!("{label}()"))),
            },
            2 if variant.ctor.is_some() => {
                let mut slots = ops.iter();
                let reference = self.fresh_reference(slots.next()?, at)?;
                let literal = self.member_literal(slots.next()?, at)?;
                Some(Source::Constructor(format!(
                    "{label}(&{reference}, {literal})"
                )))
            }
            1 => {
                let val = self.member_literal(ops.iter().next()?, at)?;
                if variant.ctor.is_some() {
                    Some(Source::Constructor(format!("{label}({val})")))
                } else {
                    let field = variant.fields.iter().next()?.name;
                    Some(Source::Constructor(format!("{label} {{ {field}: {val} }}")))
                }
            }
            _ => None,
        }
    }

    fn written_string(&self, at: Location) -> Option<Source> {
        let TerminatorKind::Call {
            func,
            destination,
            target: Some(normal),
            args,
            call_source: CallSource::Normal,
            ..
        } = self.term(at)?
        else {
            return None;
        };
        if self.mir.source_info(at).span.from_expansion()
            || !self.real_edge(at, normal.start_location())
        {
            return None;
        }
        self.string_origin(destination.ty(self.mir, self.tcx).ty)?;
        let (id, _) = func.const_fn_def()?;
        // The constructor tag comes from the resolved From impl or the
        // inherent impl, not the text of a path written at the call.
        match (
            self.raw.mir.steps.get(&loc(at))?.constructor.as_deref(),
            &args[..],
        ) {
            (Some("String::from"), [arg])
                if self
                    .tcx
                    .trait_of_assoc(id)
                    .is_some_and(|d| self.tcx.is_diagnostic_item(rustc_span::sym::From, d)) =>
            {
                let ty = arg.node.ty(self.mir, self.tcx);
                if !matches!(ty.kind(),ty::Ref(_,t,m) if t.is_str() && !m.is_mut()) {
                    return None;
                }
                let arg = self.member_literal(&arg.node, at)?;
                Some(Source::StringCall(format!("String::from({arg})")))
            }
            (Some("String::new"), [])
                if self
                    .tcx
                    .inherent_impl_of_assoc(id)
                    .and_then(|i| self.tcx.type_of(i).skip_binder().ty_adt_def())
                    .is_some_and(|a| {
                        self.tcx.is_lang_item(a.did(), rustc_hir::LangItem::String)
                    }) =>
            {
                Some(Source::StringCall("String::new()".into()))
            }
            _ => None,
        }
    }

    // A Clone::clone call borrows its receiver. Only its returned value
    // is the owned input here, including when other elements of this
    // same vector move named originals into the same variant.
    fn cloned_payload(&self, at: Location) -> Option<Source> {
        let TerminatorKind::Call {
            func,
            args,
            target: Some(to),
            call_source: CallSource::Normal,
            ..
        } = self.term(at)?
        else {
            return None;
        };
        let [arg] = &args[..] else { return None };
        let span = self.mir.source_info(at).span;
        if !self
            .tcx
            .is_lang_item(func.const_fn_def()?.0, rustc_hir::LangItem::CloneFn)
            || !self.real_edge(at, to.start_location())
            || span.from_expansion()
            || span.is_dummy()
        {
            return None;
        }
        let name = self.fresh_reference(&arg.node, at)?;
        let expr = format!("{name}.clone()");
        (self.tcx.sess.source_map().span_to_snippet(span).ok()? == expr)
            .then_some(Source::CloneCall(expr))
    }

    fn members_at(
        &self,
        md: &MoveData<'tcx>,
        receipt: Location,
        build: Location,
        root: Vec<Component>,
        strings: bool,
        members: &mut Members,
    ) {
        let mut todo = vec![(build, root, strings)];
        while let Some((read, path, strings)) = todo.pop() {
            if path.len() >= 8 {
                continue;
            }
            let Some((_, Rvalue::Aggregate(kind, ops))) = self.assignment(read) else {
                continue;
            };
            // A list-form vec! is the only supported compiler-generated
            // aggregate. Its boxed allocation is certified separately.
            if self.mir.source_info(read).span.from_expansion() && !strings {
                continue;
            }
            let Some(remaining) = self.run(read, receipt) else {
                continue;
            };
            for (operand, op) in ops.iter().enumerate() {
                if !matches!(op, Operand::Move(_)) {
                    continue;
                }
                let Some(part) = self.component(kind, operand, ops.len()) else {
                    continue;
                };
                let Some((slot, made)) = self.prior_member(md, read, op) else {
                    continue;
                };
                let ty = slot.ty(self.mir, self.tcx).ty;
                if ty.has_param() {
                    continue;
                }
                // Named vector elements already have literal and
                // reference receipts. Only follow the additional path
                // for a value that owns a resource in its own right.
                if strings
                    && path.is_empty()
                    && matches!(members.home, Home::Binding(_))
                    && !self
                        .tcx
                        .erase_and_anonymize_regions(ty)
                        .needs_drop(self.tcx, self.mir.typing_env(self.tcx))
                {
                    continue;
                }
                let Some(age) = self.run(made, read) else {
                    continue;
                };
                if self.consumer(made, slot) != Some(read)
                    || (read != receipt && self.run(made, receipt) != Some(age + remaining))
                {
                    continue;
                }
                let mut into = path.clone();
                into.push(part);
                let mut source = self.written_constructor(made);
                if source.is_none() {
                    if let Some((out, Rvalue::Aggregate(inner, fields))) = self.assignment(made) {
                        if *out != slot
                            || fields.is_empty()
                            || self.mir.source_info(made).span.from_expansion()
                        {
                            continue;
                        }
                        match self.component(inner, 0, fields.len()) {
                            Some(Component::Tuple(_)) => source = Some(Source::Tuple(fields.len())),
                            Some(Component::Variant {
                                variant_name,
                                arity: 1,
                                ..
                            }) => source = Some(Source::Variant(variant_name)),
                            Some(Component::Field { .. } | Component::Array { .. }) => (),
                            _ => continue,
                        }
                        todo.push((made, into.clone(), strings));
                    } else if let Some(StoreOrigin::Vector { normal, .. }) = self.store_origin(made)
                    {
                        if !self.real_edge(made, normal) {
                            continue;
                        }
                        if let Some(list) = self.vector_array(made) {
                            if self.run(list.build, made).is_some() {
                                todo.push((list.build, into.clone(), true));
                            }
                        } else if matches!(members.home, Home::Argument)
                            && matches!(self.term(made), Some(TerminatorKind::Call { func, args, .. })
                                if args.is_empty() && func.const_fn_def().is_some_and(|(id, _)|
                                self.tcx.is_diagnostic_item(rustc_span::Symbol::intern("vec_new"), id)))
                        {
                            // store_origin checked the standard vec! expansion.
                            source = Some(Source::EmptyVector);
                        }
                    } else if strings {
                        source = self.written_string(made);
                        if source.is_none()
                            && matches!(members.home, Home::Binding(_))
                            && matches!(
                                &into[..],
                                [Component::Array { .. }, Component::Variant { arity: 1, .. }]
                            )
                        {
                            source = self.cloned_payload(made);
                        }
                    }
                }
                let Some(source) = source else { continue };
                members.moves.push(Step {
                    source,
                    into,
                    made,
                    slot: PlaceId::new(self.tcx, slot),
                    read,
                    operand,
                    distance: (remaining, age),
                });
            }
        }
    }

    pub(super) fn named_members(
        &self,
        md: &MoveData<'tcx>,
        p: &Proven,
    ) -> Option<(Detail, String)> {
        let Fact::Store {
            dest,
            origin: Some(origin),
            iterator: false,
            ..
        } = p.fact()
        else {
            return None;
        };
        if !dest.id.projection.is_empty()
            || !dest.components.is_empty()
            || p.execution.reassignment.is_some()
        {
            return None;
        }
        let at = p.delivery()?;
        let (build, output) = match origin {
            StoreOrigin::Aggregate {
                constants: false,
                expanded: None,
                ..
            } => {
                let (out, Rvalue::Aggregate(..)) = self.assignment(at)? else {
                    return None;
                };
                (at, *out)
            }
            StoreOrigin::Vector { normal, list: None } => {
                let TerminatorKind::Call {
                    destination,
                    target: Some(ret),
                    ..
                } = self.term(at)?
                else {
                    return None;
                };
                if ret.start_location() != *normal || !self.real_edge(at, *normal) {
                    return None;
                }
                let list = self.vector_array(at)?;
                self.run(list.build, at)?;
                (list.build, *destination)
            }
            _ => return None,
        };
        if output.as_local().is_none()
            || self.named(output)?.id != dest.id
            || !self.reachable.contains(&at)
            || self.mir[at.block].is_cleanup
        {
            return None;
        }
        let mut m = Members {
            home: Home::Binding(dest.name.clone()),
            moves: vec![],
        };
        self.members_at(md, at, build, vec![], build != at, &mut m);
        // Directly named vector string elements and transfers of a
        // named input have their own proofs. Keep them exactly once.
        m.moves.retain(|s| {
            !matches!(s.source, Source::StringCall(_))
                || s.into
                    .iter()
                    .filter(|part| matches!(part, Component::Array { .. }))
                    .count()
                    > 1
        });
        let leaves: Vec<_> = m
            .moves
            .iter()
            .filter(|m| {
                matches!(
                    m.source,
                    Source::Constructor(_) | Source::StringCall(_) | Source::CloneCall(_)
                )
            })
            .map(|m| m.into.clone())
            .collect();
        m.moves
            .retain(|m| leaves.iter().any(|p| p.starts_with(&m.into)));
        m.finish(at)
    }
}

impl<'tcx> Compiler<'_, 'tcx> {
    // A vec! delivered *as an argument* is not a named binding.
    // Keep the independent argument/receiver proof, including its
    // exact slot and any loop cue. Never infer a call merely from
    // seeing an element construction earlier in this body.
    pub(super) fn supplied_members(
        &self,
        md: &MoveData<'tcx>,
        p: &Proven,
    ) -> Option<(Detail, String)> {
        let (make, call, argument, slot, vector) = match (p.fact(), p.route()) {
            (
                Fact::Relay {
                    mode: RelayMode::Direct(Pass::Move) | RelayMode::ForLoop(Pass::Move),
                    argument,
                    passed,
                    ..
                },
                &[make, call],
            ) => (make, call, *argument, passed, true),
            (Fact::Constructed { passed, slot, .. }, &[make, call]) => {
                (make, call, passed.argument, slot, false)
            }
            // A nested input can already be described on the return
            // arrow of its consumer. Its route contains only that
            // consumer. Recover the vector call from the *same* input.
            (
                Fact::Result {
                    via:
                        ResultPath::WithInputs {
                            how: Pass::Move,
                            first,
                            second: None,
                            ..
                        },
                    ..
                },
                &[call],
            ) if matches!(p.domain.witness, MarkWitness::Edge(at,to)
                if at == call && self.real_edge(at,to))
                && self.real_edge(first.call, first.normal) =>
            {
                (first.call, call, first.argument, &first.temporary, true)
            }
            _ => return None,
        };
        let TerminatorKind::Call { args, .. } = self.term(call)? else {
            return None;
        };
        let op = &args.get(argument.checked_sub(1)?)?.node;
        let (tmp, def) = self.prior_member(md, call, op)?;
        if def != make
            || PlaceId::new(self.tcx, tmp) != *slot
            || self.consumer(make, tmp) != Some(call)
            || !self.reachable.contains(&call)
            || self.mir[call.block].is_cleanup
        {
            return None;
        }
        self.run(make, call)?;
        let (build, home) = if vector {
            let StoreOrigin::Vector { normal, .. } = self.store_origin(make)? else {
                return None;
            };
            if !self.real_edge(make, normal) {
                return None;
            }
            let list = self.vector_array(make)?;
            self.run(list.build, make)?;
            (
                list.build,
                Home::Vector {
                    only_input: args.len() == 1,
                },
            )
        } else {
            let (q, Rvalue::Aggregate(kind, fields)) = self.assignment(make)? else {
                return None;
            };
            if *q != tmp || self.mir.source_info(make).span.from_expansion() {
                return None;
            }
            match self.component(kind, 0, fields.len())? {
                Component::Field { .. } | Component::Variant { .. } => (make, Home::Argument),
                _ => return None,
            }
        };
        let mut m = Members {
            home,
            moves: vec![],
        };
        self.members_at(md, call, build, vec![], vector, &mut m);
        if !m.moves.iter().any(|s| {
            matches!(
                s.source,
                Source::StringCall(_) | Source::Constructor(_) | Source::EmptyVector
            )
        }) {
            return None;
        }
        m.finish(call)
    }
}
