//! An existing result glyph sometimes names only the newly made
//! temporary. Require a normal run, exact move operands and a written
//! argument enclosing the construction before describing its destination.
use super::*;
use crate::row_space::RowOf;

#[derive(Debug, Serialize)]
pub(in super::super) enum Transfer {
    Result {
        receiver: String,
        argument: usize,
        passed: PlaceId,
        parts: Vec<Component>,
        #[serde(serialize_with = "locations")]
        route: Vec<Location>,
    },
    Array {
        element: String,
        slot: PlaceId,
        #[serde(serialize_with = "locations")]
        elements: Vec<Location>,
        #[serde(serialize_with = "location")]
        build: Location,
    },
}

impl<'tcx> Compiler<'_, 'tcx> {
    // Start with the already checked result, then use the very same
    // forward search as a relay on the outer function's glyph.
    fn packed_result(&self, p: &Proven) -> Option<Transfer> {
        let Fact::Result {
            via: ResultPath::Scratch,
            callee,
            dest,
        } = p.fact()
        else {
            return None;
        };
        let MarkWitness::Edge(call, normal) = p.domain.witness else {
            return None;
        };
        if !matches!(p.domain.mark,MarkRef::Operand(m) if m==call)
            || p.route() != [call]
            || dest.ty != Category::Value
        {
            return None;
        }
        let (
            to,
            _,
            route,
            Fact::Relay {
                mode:
                    RelayMode::Packed {
                        parts,
                        how: Pass::Move,
                    },
                callee: source,
                receiver,
                argument,
                passed,
            },
        ) = self.handoff(call)?
        else {
            return None;
        };
        (to == normal && source == *callee && route.len() == parts.len() + 2).then_some(
            Transfer::Result {
                receiver,
                argument,
                passed,
                parts,
                route,
            },
        )
    }

    // A tuple struct built from constants has no call terminator. The
    // array's call result is an available surface for those elements
    // only if every one is newly built and moved by value.
    fn array_elements(&self, p: &Proven) -> Option<Transfer> {
        let Fact::Result {
            via: ResultPath::Whole,
            ..
        } = p.fact()
        else {
            return None;
        };
        let MarkWitness::Edge(call, _) = p.domain.witness else {
            return None;
        };
        let TerminatorKind::Call { func, args, .. } = self.term(call)? else {
            return None;
        };
        if p.route() != [call]
            || !self.tcx.is_lang_item(
                func.const_fn_def()?.0,
                rustc_hir::LangItem::IntoIterIntoIter,
            )
            || args.len() != 1
        {
            return None;
        }
        let slot = args[0].node.place()?;
        let build = self.prior(slot, call)?;
        let (_, Rvalue::Aggregate(k, values)) = self.assignment(build)? else {
            return None;
        };
        let AggregateKind::Array(t) = **k else {
            return None;
        };
        let adt = t.ty_adt_def()?;
        if !adt.is_struct() || values.is_empty() {
            return None;
        }
        let elements = values
            .iter()
            .map(|op| {
                let item = self.prior(op.place()?, build)?;
                let (_, Rvalue::Aggregate(kind, fields)) = self.assignment(item)? else {
                    return None;
                };
                (matches!(**kind,AggregateKind::Adt(def,_,_,_,None) if def==adt.did())
                    && fields.iter().all(|f| matches!(f, Operand::Constant(_))))
                .then_some(item)
            })
            .collect::<Option<Vec<_>>>()?;
        Some(Transfer::Array {
            element: self.tcx.item_name(adt.did()).to_string(),
            slot: PlaceId::new(self.tcx, slot),
            elements,
            build,
        })
    }

    // Verify backwards from the actual operand on the outer Call.
    // Check rustc's MoveOut table as well as Operand::Move (even a
    // Copy type can appear in an Operand::Move). A sibling component
    // or a field with an unrelated reaching definition cannot qualify.
    fn check_component_move(&self, p: &Proven, link: &Transfer, md: &MoveData<'tcx>) -> Option<()> {
        let MarkWitness::Edge(origin, normal) = p.domain.witness else {
            return None;
        };
        let Fact::Result { dest, callee, .. } = p.fact() else {
            return None;
        };
        let TerminatorKind::Call {
            func,
            target: Some(target),
            destination,
            call_source: CallSource::Normal,
            ..
        } = self.term(origin)?
        else {
            return None;
        };
        if normal != target.start_location()
            || !self.real_edge(origin, normal)
            || self.callee(origin, func)?.as_str() != callee
            || dest.id != PlaceId::new(self.tcx, *destination)
        {
            return None;
        }
        let (call, ordinal, passed) = match link {
            Transfer::Result {
                route,
                argument,
                passed,
                ..
            } => (*route.last()?, argument.checked_sub(1)?, passed),
            Transfer::Array { slot, .. } => (origin, 0, slot),
        };
        let TerminatorKind::Call {
            args,
            func,
            call_source: CallSource::Normal,
            ..
        } = self.term(call)?
        else {
            return None;
        };
        let a = args.get(ordinal)?;
        let span = self.mir.source_info(call).span;
        if span.is_dummy()
            || span.from_expansion()
            || a.span.from_expansion()
            || !span.contains(a.span)
            || self.tcx.row_of(span) != self.tcx.row_of(span.shrink_to_hi())
            || a.node.place().map(|q| PlaceId::new(self.tcx, q)).as_ref() != Some(passed)
        {
            return None;
        }
        let moved = |op: &Operand<'tcx>, def: Location, at: Location| {
            let Operand::Move(q) = op else { return None };
            let local = q.as_local()?;
            let src = self.mir.source_info(def).span;
            if src.is_dummy()
                || src.from_expansion()
                || !a.span.contains(src)
                || self.passing(op)? != Pass::Move
                || self.prior(*q, at)? != def
                || self.consumer(def, *q)? != at
                || self.run(def, at)? == 0
                || self.exposed.contains(&local)
                || !md.loc_map[at]
                    .iter()
                    .any(|&i| md.move_paths[md.moves[i].path].place == *q)
            {
                return None;
            }
            Some(*q)
        };
        match link {
            Transfer::Result {
                receiver,
                parts,
                route,
                ..
            } => {
                let [start, builds @ .., end] = route.as_slice() else {
                    return None;
                };
                let (def, _) = func.const_fn_def()?;
                if *start != origin
                    || *end != call
                    || builds.len() != parts.len()
                    || builds.is_empty()
                    || self.callee(call, func)?.as_str() != receiver
                    || self.invocation(call, func)
                    || self
                        .tcx
                        .opt_associated_item(def)
                        .is_some_and(|x| x.is_method())
                        && args.len() > 1
                {
                    return None;
                }
                let mut op = &a.node;
                let mut at = call;
                for (part, &build) in parts.iter().zip(builds.iter().rev()) {
                    let q = moved(op, build, at)?;
                    let (dst, Rvalue::Aggregate(k, fields)) = self.assignment(build)? else {
                        return None;
                    };
                    let index = match part {
                        Component::Array { index, .. }
                        | Component::Tuple(index)
                        | Component::Field { index, .. }
                        | Component::Variant { index, .. } => *index,
                    };
                    if *dst != q || self.component(k, index, fields.len())? != *part {
                        return None;
                    }
                    op = fields.get(rustc_abi::FieldIdx::from_usize(index))?;
                    at = build;
                }
                (moved(op, origin, at)? == *destination).then_some(())
            }
            Transfer::Array {
                element,
                elements,
                build,
                ..
            } => {
                let q = moved(&a.node, *build, call)?;
                let (dst, Rvalue::Aggregate(k, values)) = self.assignment(*build)? else {
                    return None;
                };
                let AggregateKind::Array(t) = **k else {
                    return None;
                };
                let adt = t.ty_adt_def()?;
                if q != *dst
                    || values.len() != elements.len()
                    || elements.is_empty()
                    || self.tcx.item_name(adt.did()).as_str() != element
                    || !adt.is_struct()
                    || !self.tcx.is_lang_item(
                        func.const_fn_def()?.0,
                        rustc_hir::LangItem::IntoIterIntoIter,
                    )
                {
                    return None;
                }
                for (op, &def) in values.iter().zip(elements) {
                    let item = moved(op, def, *build)?;
                    let (out, Rvalue::Aggregate(tag, fields)) = self.assignment(def)? else {
                        return None;
                    };
                    if item != *out
                        || !matches!(**tag,AggregateKind::Adt(id,_,_,_,None) if id==adt.did())
                        || fields.iter().any(|f| !matches!(f, Operand::Constant(_)))
                    {
                        return None;
                    }
                }
                Some(())
            }
        }
    }

    pub(super) fn component_moves(&self, out: &mut [Proven], md: &MoveData<'tcx>) {
        for p in out {
            if p.execution.phrase.is_some()
                || p.execution.input.is_some()
                || p.execution.called.is_some()
                || p.execution.interval.is_some()
                || p.execution.written.is_some()
                || p.capture.is_some()
                || p.expansion.is_some()
            {
                continue;
            }
            let Some(link) = self.packed_result(p).or_else(|| self.array_elements(p)) else {
                continue;
            };
            if self.check_component_move(p, &link, md).is_none() {
                continue;
            }
            p.execution.component_move = Some(link);
            p.execution.input = self.call_input_name(p);
            let (a, b) = templates::render(p);
            if a.split_whitespace().count() > 25 || b.split_whitespace().count() > 25 {
                p.execution.component_move = None;
                p.execution.input = None;
            }
        }
    }
}
