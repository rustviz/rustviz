//! A call can take a constructed input even when the renderer has
//! no column for the intermediate product. Bind the occurrence to an
//! existing call receipt, then verify the consumer and each operand.
use super::*;

#[derive(Debug)]
pub(in super::super::super::super) enum Product {
    Value(String),
    LiteralStruct {
        value: String,
        receipt: String,
    },
    Tuple {
        inputs: Vec<String>,
        in_array: bool,
    },
    Record {
        name: String,
        fields: Vec<(String, String)>,
    },
}

#[derive(Debug)]
pub(in super::super::super::super) struct Input {
    pub callee: String,
    pub number: Option<usize>,
    pub receiver: bool,
    pub caption: bool,
    pub moved: bool,
    pub inner_box: bool,
    pub product: Product,
}

impl<'tcx> Compiler<'_, 'tcx> {
    // A comparison can be the only mark for a call. Its existing proof
    // names a loan of the result. Follow that exact local back to the
    // call, then the input tuple and its two shared string references.
    // The tuple is Copy even when all three MIR operands say "move".
    pub(in super::super) fn compared_tuple(
        &self,
        p: &Proven,
        d: &Delivery,
    ) -> Option<(Detail, String)> {
        let Some(Parcel::Assertion {
            operand,
            failure: false,
            ..
        }) = d.parcel
        else {
            return None;
        };
        let ItemOrigin::Borrow {
            issue,
            source,
            kind: LoanKind::Shared,
            ..
        } = &d.origin
        else {
            return None;
        };
        if operand > 1
            || !d.components.is_empty()
            || p.route().first() != Some(issue)
            || !matches!(p.domain.witness, MarkWitness::Point(Cut::At(at)) if at == d.read)
        {
            return None;
        }
        let (_, Rvalue::Ref(_, BorrowKind::Shared, result)) = self.assignment(*issue)? else {
            return None;
        };
        let call = self.prior(*result, *issue)?;
        let TerminatorKind::Call {
            destination,
            target: Some(next),
            func,
            args,
            call_source: CallSource::Normal,
            ..
        } = self.term(call)?
        else {
            return None;
        };
        let (def, _) = func.const_fn_def()?;
        if result.as_local().is_none()
            || result != destination
            || source.id != PlaceId::new(self.tcx, *result)
            || self.invocation(call, func)
            || self
                .tcx
                .opt_associated_item(def)
                .is_some_and(|i| i.is_method())
            || self.mir.source_info(call).span.from_expansion()
            || !self.real_edge(call, next.start_location())
            || self.run(call, *issue).is_none()
        {
            return None;
        }
        let mut tuples = args.iter().enumerate().filter_map(|(i, arg)| {
            let tmp = arg.node.place()?;
            let build = self.prior(tmp, call)?;
            let (out, Rvalue::Aggregate(kind, fields)) = self.assignment(build)? else {
                return None;
            };
            if *out != tmp
                || !matches!(kind.as_ref(), AggregateKind::Tuple)
                || !matches!(self.passing(&arg.node)?, Pass::ByValue | Pass::Copy)
                || self.mir.source_info(build).span.from_expansion()
                || self.consumer(build, tmp) != Some(call)
                || self.run(build, call).is_none()
            {
                return None;
            }
            if fields.len() != 2 {
                return None;
            }
            let mut pair = fields.iter();
            let (first, a) = self.string_reference(build, pair.next()?)?;
            let (second, b) = self.string_reference(build, pair.next()?)?;
            Some((
                i,
                [first, second],
                format!("{a}, {b}, {build:?} {tmp:?} = {fields:?}"),
            ))
        });
        let (i, fields, evidence) = tuples.next()?;
        if tuples.next().is_some() {
            return None;
        }
        Some((
            Detail::ComparedTuple {
                operand,
                callee: self.callee(call, func)?,
                argument: i + 1,
                fields,
            },
            format!("{evidence}, operand {i} at {call:?}, result {result:?} borrowed at {issue:?}"),
        ))
    }

    fn string_reference(&self, build: Location, op: &Operand<'tcx>) -> Option<(String, String)> {
        let slot = op.place()?;
        let loan = self.prior(slot, build)?;
        let (out, Rvalue::Ref(_, BorrowKind::Shared, src)) = self.assignment(loan)? else {
            return None;
        };
        if *out != slot
            || self.consumer(loan, slot) != Some(build)
            || src.projection[..] != [ProjectionElem::Deref]
            || !src.ty(self.mir, self.tcx).ty.is_str()
            || self.mir.source_info(loan).span.from_expansion()
        {
            return None;
        }
        let ptr = Place::from(src.local);
        let write = self.prior(ptr, loan)?;
        let (target, Rvalue::Use(literal)) = self.assignment(write)? else {
            return None;
        };
        if *target != ptr {
            return None;
        }
        self.run(write, loan)?;
        self.run(loan, build)?;
        Some((
            self.member_literal(literal, write)?,
            format!("{write:?} {ptr:?} = {literal:?}, {loan:?} {slot:?} = &{src:?}"),
        ))
    }

    fn call_site(&self, p: &Proven) -> Option<(Location, bool)> {
        match (p.fact(), &p.domain.witness) {
            (Fact::Result { .. } | Fact::Relay { .. }, MarkWitness::Edge(at, to))
                if p.route().first() == Some(at) && self.real_edge(*at, *to) =>
            {
                Some((*at, false))
            }
            (
                Fact::Caption {
                    label: captions::Label::Function { name, .. },
                },
                MarkWitness::Point(Cut::Before(at)),
            ) => {
                let TerminatorKind::Call { func, args, .. } = self.term(*at)? else {
                    return None;
                };
                // Most function labels have no freshly constructed
                // input. Avoid a backwards CFG walk for those calls.
                let product = args.iter().any(|a| {
                    a.node
                        .place()
                        .and_then(|p| p.as_local())
                        .and_then(|l| self.definitions.get(&l))
                        .is_some_and(|defs| {
                            matches!(defs.as_slice(), [def]
                            if matches!(self.assignment(*def), Some((_, Rvalue::Aggregate(..)))))
                        })
                });
                if !product
                    || self.branch(*at).is_some()
                    || self.callee(*at, func)?.as_str() != name
                    || self.invocation(*at, func)
                {
                    return None;
                }
                Some((*at, true))
            }
            _ => None,
        }
    }

    fn array_static(&self, build: Location, op: &Operand<'tcx>) -> Option<String> {
        let tmp = op.place()?;
        tmp.as_local()?;
        let issue = self.prior(tmp, build)?;
        let (dst, Rvalue::Ref(_, BorrowKind::Shared, source)) = self.assignment(issue)? else {
            return None;
        };
        if *dst != tmp
            || source.projection[..] != [ProjectionElem::Deref]
            || self.mir.source_info(issue).span.from_expansion()
        {
            return None;
        }
        let addr = Place::from(source.local);
        let LocalInfo::StaticRef {
            def_id,
            is_thread_local: false,
        } = *self.mir.local_decls[source.local].local_info()
        else {
            return None;
        };
        let &[def] = self.definitions.get(&source.local)?.as_slice() else {
            return None;
        };
        let (out, Rvalue::Use(Operand::Constant(c))) = self.assignment(def)? else {
            return None;
        };
        if *out != addr
            || c.check_static_ptr(self.tcx) != Some(def_id)
            || !def_id.is_local()
            || self.tcx.is_mutable_static(def_id)
            || self.run(def, issue)? != 1
            || self.consumer(issue, tmp) != Some(build)
            || self.run(issue, build).is_none()
        {
            return None;
        }
        Some(format!("[&{}]", self.tcx.def_path_str(def_id)))
    }

    fn product_input(
        &self,
        md: &MoveData<'tcx>,
        call: Location,
        op: &Operand<'tcx>,
    ) -> Option<(Pass, Product, String)> {
        let slot = op.place()?;
        // Most call inputs are not fresh aggregates. Do the constant
        // time lookup before walking any part of their control flow.
        let &[make] = self.definitions.get(&slot.as_local()?)?.as_slice() else {
            return None;
        };
        let (out, Rvalue::Aggregate(kind, ops)) = self.assignment(make)? else {
            return None;
        };
        if slot.ty(self.mir, self.tcx).ty.has_param() {
            return None;
        }
        let pass = self.passing(op)?;
        if pass == Pass::Move {
            self.moved_member(md, call, op)?;
        }
        // Range syntax is lowered by rustc. Limit this exception to
        // the actual range lang item and explicit constant bounds.
        let span = self.mir.source_info(make).span;
        let range = matches!(**kind, AggregateKind::Adt(id,_,_,_,None)
            if self.tcx.is_lang_item(id,rustc_hir::LangItem::Range) && ops.len()==2);
        if self.prior(slot, call)? != make
            || *out != slot
            || ops.is_empty()
            || span.from_expansion()
                && !(range && span.is_desugaring(rustc_span::DesugaringKind::RangeExpr))
            || self.consumer(make, slot) != Some(call)
        {
            return None;
        }
        self.run(make, call)?;
        let mut evidence = format!("{make:?}: {slot:?} = {kind:?} {ops:?}, {call:?} {op:?}");
        if range {
            let mut values = ops.iter();
            let start = self.member_literal(values.next()?, make)?;
            let end = self.member_literal(values.next()?, make)?;
            return Some((
                pass,
                Product::Value(format!("the range {start}..{end}")),
                evidence,
            ));
        }
        let mut content = Members {
            home: Home::Argument,
            moves: vec![],
        };
        let mut inner = make;
        let mut in_array = false;
        if let AggregateKind::Array(_) = kind.as_ref() {
            if ops.len() != 1 {
                return None;
            }
            let only = ops.iter().next()?;
            if let Some(text) = self.array_static(make, only) {
                return Some((pass, Product::Value(text), evidence));
            }
            let (tmp, def) = self.prior_member(md, make, only)?;
            if self.consumer(def, tmp) != Some(make) || self.run(def, make).is_none() {
                return None;
            }
            let (_, Rvalue::Aggregate(tuple, _)) = self.assignment(def)? else {
                return None;
            };
            if !matches!(tuple.as_ref(), AggregateKind::Tuple) {
                return None;
            }
            evidence.push_str(&format!(", element zero from {def:?} {tmp:?}"));
            inner = def;
            in_array = true;
        }
        let (_, Rvalue::Aggregate(k, fields)) = self.assignment(inner)? else {
            return None;
        };
        if self.mir.source_info(inner).span.from_expansion() || !(1..=3).contains(&fields.len()) {
            return None;
        }
        let form = self.component(k, 0, fields.len())?;
        if !matches!(form, Component::Tuple(_) | Component::Field { .. }) {
            return None;
        }
        if let Component::Field { adt, .. } = &form {
            if let Some(Source::Constructor(value)) = self.written_constructor(inner) {
                // Keep the same argument receipt as an ordinary
                // constructed input, including named vs tuple syntax.
                let AggregateKind::Adt(id, v, ..) = **k else {
                    return None;
                };
                let product = if pass == Pass::Move && fields.len() == 1 {
                    let receipt = if self.tcx.adt_def(id).variant(v).ctor.is_some() {
                        format!("{adt}(…)")
                    } else {
                        format!("{adt} {{ … }}")
                    };
                    Product::LiteralStruct { value, receipt }
                } else {
                    Product::Value(value)
                };
                return Some((pass, product, evidence));
            }
        }
        self.members_at(md, call, inner, vec![], false, &mut content);
        let mut inputs = vec![];
        let mut labels = vec![];
        let mut moves = Vec::new();
        for (i, f) in fields.iter().enumerate() {
            if let Component::Field { field, .. } = self.component(k, i, fields.len())? {
                labels.push(field)
            }
            if let Some(literal) = self.member_literal(f, inner) {
                inputs.push(literal);
                continue;
            }
            let step = content
                .moves
                .iter()
                .find(|s| s.read == inner && s.operand == i && s.into.len() == 1)?;
            inputs.push(match &step.source {
                Source::Constructor(label) => label.clone(),
                Source::Absent => "None".to_owned(),
                _ => return None,
            });
            moves.push((i, step.distance));
            evidence.push_str(&format!(", {step:?}"));
        }
        let product = match form {
            Component::Tuple(_)
                if moves.len() == inputs.len()
                    && inputs.len() > 1
                    && (!in_array || inputs.len() == 2) =>
            {
                Product::Tuple { inputs, in_array }
            }
            Component::Tuple(_) if !in_array && inputs.len() > 1 => {
                Product::Value(format!("({})", inputs.join(", ")))
            }
            Component::Field { adt, .. } if moves.len() == inputs.len() => {
                moves.sort_by_key(|(_, distance)| std::cmp::Reverse(*distance));
                Product::Record {
                    name: adt,
                    fields: moves
                        .into_iter()
                        .map(|(i, _)| (labels[i].clone(), inputs[i].clone()))
                        .collect(),
                }
            }
            _ => return None,
        };
        Some((pass, product, evidence))
    }

    pub(in super::super) fn packed_input(
        &self,
        md: &MoveData<'tcx>,
        p: &Proven,
    ) -> Option<(Detail, String)> {
        let (call, caption) = self.call_site(p)?;
        let TerminatorKind::Call {
            args,
            func,
            call_source: CallSource::Normal,
            ..
        } = self.term(call)?
        else {
            return None;
        };
        if self.mir.source_info(call).span.from_expansion()
            || self.invocation(call, func)
            || !self.reachable.contains(&call)
            || self.mir[call.block].is_cleanup
        {
            return None;
        }
        let (def, _) = func.const_fn_def()?;
        let callee = self.callee(call, func)?;
        let method = self
            .tcx
            .opt_associated_item(def)
            .is_some_and(|item| item.is_method());
        let mut inputs = args
            .iter()
            .enumerate()
            .filter_map(|(i, arg)| self.product_input(md, call, &arg.node).map(|s| (i, s)));
        let (i, (pass, product, path)) = inputs.next()?;
        if inputs.next().is_some() || method && i != 0 {
            return None;
        }
        // A fallback function label can be shared by repeated call
        // sites. Require a unique occurrence in this body, independent
        // of lines, before adding any information to that label.
        let outer = if caption
            && pass == Pass::Move
            && matches!(
                product,
                Product::Tuple {
                    in_array: false,
                    ..
                }
            ) {
            self.enclosing_box(md, call)
        } else {
            None
        };
        if caption
            && self.reachable.iter().any(|&other| {
                // The implicit conversion inserted for a for loop
                // has no written function token of its own.
                if other == call
                    || Some(other) == outer
                    || self
                        .mir
                        .source_info(other)
                        .span
                        .is_desugaring(rustc_span::DesugaringKind::ForLoop)
                {
                    return false;
                }
                let Some(TerminatorKind::Call { func: alt, .. }) = self.term(other) else {
                    return false;
                };
                alt.const_fn_def().is_some_and(|(d, _)| d == def)
                    || self.callee(other, alt).as_ref() == Some(&callee)
            })
        {
            return None;
        }
        let proof = Input {
            callee,
            number: (!method && args.len() > 1).then_some(i + 1),
            receiver: method,
            caption,
            moved: pass == Pass::Move,
            inner_box: outer.is_some(),
            product,
        };
        Some((
            Detail::Input(proof),
            format!("{path}, operand {i} of {def:?}"),
        ))
    }
}
