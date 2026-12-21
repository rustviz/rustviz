//! A function item and a copy of a noncapturing closure have
//! different Cast kinds. Neither is a call of that item or closure.
use super::*;
use rustc_middle::ty::adjustment::PointerCoercion;

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub(in crate::text_oracle::v2) struct Function {
    #[serde(serialize_with = "location")]
    pub cast: Location,
    pub slot: PlaceId,
    pub source: Callable,
    #[serde(serialize_with = "location")]
    pub call: Location,
    pub argument: usize,
    pub label: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    peer: Option<CapturedArgument>,
}

// The second operand is the reason the call can be described on
// that outer column. Its loan is distinct from the item coercion.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
struct CapturedArgument {
    #[serde(serialize_with = "location")]
    reserve: Location,
    slot: PlaceId,
    position: usize,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub(in crate::text_oracle::v2) enum Callable {
    Item {
        name: String,
        item: u32,
    },
    Closure {
        source: Named,
        closure: u32,
        #[serde(serialize_with = "location")]
        copy: Location,
        stage: PlaceId,
    },
}

impl<'tcx> Compiler<'_, 'tcx> {
    fn function_input(&self, call: Location, i: usize, md: &MoveData<'tcx>) -> Option<Function> {
        let operand::Target {
            slot,
            expression,
            label,
            comparison,
            ..
        } = self.pointer_target(call, i, md)?;
        let &[cast] = self.definitions.get(&slot.local)?.as_slice() else {
            return None;
        };
        let (dest, Rvalue::Cast(CastKind::PointerCoercion(coercion, _), op, ty)) =
            self.assignment(cast)?
        else {
            return None;
        };
        let rustc_hir::ExprKind::Path(ref path) = expression.kind else {
            return None;
        };
        let span = self.mir.source_info(cast).span;
        let tcx = self.tcx;
        let erased = |t| tcx.erase_and_anonymize_regions(t);
        if comparison
            || !matches!(ty.kind(), ty::FnPtr(..))
            || *dest != slot
            // The regions in the cast and the destination declaration
            // can have different inference variables. Compare the
            // signature, preserving the higher-ranked binder.
            || erased(slot.ty(self.mir, tcx).ty) != erased(*ty)
            || span.from_expansion()
            || !span.source_equal(expression.span)
            || !self.prefix_from(call, |at| at == cast)
        {
            return None;
        }
        self.run(cast, call)?;
        self.reaches_pointer_call(cast, slot, call)?;
        let tabs = tcx.typeck(expression.hir_id.owner.def_id);
        if erased(tabs.expr_ty_adjusted_opt(expression)?) != erased(*ty)
            || erased(tabs.expr_ty_opt(expression)?) != erased(op.ty(self.mir, tcx))
        {
            return None;
        }
        let name = self.pointer_spelling(expression.span)?;
        let res = tabs.qpath_res(path, expression.hir_id);
        let source = match (coercion, op) {
            (PointerCoercion::ReifyFnPointer(_), Operand::Constant(_)) => {
                let (def, _) = op.const_fn_def()?;
                if !def.is_local()
                    || !matches!(tcx.def_kind(def), rustc_hir::def::DefKind::Fn)
                    || res.opt_def_id() != Some(def)
                {
                    return None;
                }
                Callable::Item {
                    name,
                    item: def.index.as_u32(),
                }
            }
            (PointerCoercion::ClosureFnPointer(_), Operand::Move(stage)) => {
                let ty::Closure(def, args) = *stage.ty(self.mir, tcx).ty.kind() else {
                    return None;
                };
                if !matches!(res, rustc_hir::def::Res::Local(_))
                    || !args.as_closure().upvar_tys().is_empty()
                    || !tcx.closure_captures(def.as_local()?).is_empty()
                    || md.loc_map[cast]
                        .iter()
                        .filter(|&&k| md.move_paths[md.moves[k].path].place == *stage)
                        .count()
                        != 1
                {
                    return None;
                }
                let copy = self.prior(*stage, cast)?;
                let (staging, Rvalue::Use(Operand::Copy(place))) = self.assignment(copy)? else {
                    return None;
                };
                let source = self.named(*place)?;
                if *staging != *stage
                    || place.as_local().is_none()
                    || source.name != name
                    || copy.successor_within_block() != cast
                    || !self.real_edge(copy, cast)
                    || !self.mir.source_info(copy).span.source_equal(span)
                {
                    return None;
                }
                Callable::Closure {
                    source,
                    closure: def.index.as_u32(),
                    copy,
                    stage: PlaceId::new(tcx, *stage),
                }
            }
            _ => return None,
        };
        Some(Function {
            cast,
            slot: PlaceId::new(tcx, slot),
            source,
            call,
            argument: i + 1,
            label,
            peer: None,
        })
    }

    fn function_mark(&self, f: &Function, p: &Proven) -> Option<u8> {
        match (&f.source, p.fact(), &p.domain.witness) {
            (
                Callable::Closure { source, copy, .. },
                Fact::Copy {
                    source: from,
                    to: Destination::Unspecified,
                    ..
                },
                MarkWitness::Point(Cut::At(at)),
            ) if source == from && copy == at => Some(0),
            // The dot on the exact receiving binding, after this
            // invocation returns. A diverging call has no such point.
            (
                Callable::Item { .. },
                Fact::Store { dest, .. },
                MarkWitness::Point(Cut::AfterNormal(call)),
            ) if *call == f.call => {
                let TerminatorKind::Call {
                    destination,
                    target: Some(target),
                    ..
                } = self.term(*call)?
                else {
                    return None;
                };
                (self.real_edge(*call, target.start_location())
                    && self.named(*destination).as_ref() == Some(dest))
                .then_some(0)
            }
            (
                Callable::Item { .. },
                Fact::Result {
                    dest,
                    via: ResultPath::Whole,
                    ..
                },
                MarkWitness::Edge(call, to),
            ) if *call == f.call => {
                let TerminatorKind::Call {
                    destination,
                    target: Some(target),
                    ..
                } = self.term(*call)?
                else {
                    return None;
                };
                (p.route() == [*call]
                    && *to == target.start_location()
                    && self.real_edge(*call, *to)
                    && dest.id == PlaceId::new(self.tcx, *destination))
                .then_some(1)
            }
            (
                Callable::Item { .. },
                Fact::Copy {
                    to: Destination::Call { .. },
                    ..
                }
                | Fact::Move {
                    to: Destination::Call { .. },
                    ..
                }
                | Fact::Borrow {
                    to: Some(Destination::Call { .. }),
                    ..
                },
                _,
            ) if p.delivery() == Some(f.call) => Some(2),
            _ => None,
        }
    }

    // A diverging call has no result column. A loan in its argument
    // list can still have a visible home in the outer environment.
    // Only use that home for a conversion in the same closure body
    // and on the same uninterrupted visit. Recheck the reborrow,
    // the argument position and the move into this exact call.
    fn captured_argument(
        &self,
        f: &Function,
        p: &Proven,
        md: &MoveData<'tcx>,
    ) -> Option<CapturedArgument> {
        let capture = p.capture()?;
        let Fact::Borrow {
            loan,
            to: None,
            usage: None,
            formatting: None,
        } = p.fact()
        else {
            return None;
        };
        let MarkWitness::Point(Cut::At(start)) = p.domain.witness else {
            return None;
        };
        let TerminatorKind::Call {
            args, target: None, ..
        } = self.term(f.call)?
        else {
            return None;
        };
        if !matches!(f.source, Callable::Item { .. })
            || p.both.is_some()
            || p.contrast.is_some()
            || p.departure.is_some()
            || p.execution.poll.is_some()
            || p.execution.phrase.is_some()
            || !capture.through.is_empty()
            || !capture.other_sites.is_empty()
            || loan.source != capture.source
            || loan.kind != LoanKind::Mutable
            || self.issues.get(&start) != Some(&loan.index?)
        {
            return None;
        }
        self.run(f.cast, start)?;
        let reserve = start.successor_within_block();
        let (
            from,
            Rvalue::Ref(
                _,
                BorrowKind::Mut {
                    kind: MutBorrowKind::Default,
                },
                place,
            ),
        ) = self.assignment(start)?
        else {
            return None;
        };
        let (
            slot,
            Rvalue::Ref(
                _,
                BorrowKind::Mut {
                    kind: MutBorrowKind::TwoPhaseBorrow,
                },
                base,
            ),
        ) = self.assignment(reserve)?
        else {
            return None;
        };
        let mut uses = args
            .iter()
            .enumerate()
            .filter(|(_, arg)| matches!(arg.node, Operand::Move(q) if q == *slot));
        let (i, arg) = uses.next()?;
        if uses.next().is_some()
            || i + 1 <= f.argument
            || PlaceId::new(self.tcx, *place) != capture.source.id
            || !self.real_edge(start, reserve)
            || base.projection.as_slice() != [ProjectionElem::Deref]
            || from.as_local() != Some(base.local)
            || self.definitions.get(&slot.as_local()?)?.as_slice() != [reserve]
            || !self.mir.source_info(start).span.source_equal(arg.span)
            || !self.mir.source_info(reserve).span.source_equal(arg.span)
            || md.loc_map[f.call]
                .iter()
                .filter(|&&m| md.move_paths[md.moves[m].path].place == *slot)
                .count()
                != 1
        {
            return None;
        }
        self.reaches_pointer_call(reserve, *slot, f.call)?;
        Some(CapturedArgument {
            reserve,
            slot: PlaceId::new(self.tcx, *slot),
            position: i + 1,
        })
    }

    pub(super) fn function_inputs(&self, proofs: &mut [Proven], md: &MoveData<'tcx>) {
        for &call in &self.uses.calls {
            let Some(TerminatorKind::Call { args, .. }) = self.term(call) else {
                continue;
            };
            if !self.reachable.contains(&call) {
                continue;
            }
            for (i, arg) in args.iter().enumerate() {
                let Operand::Move(place) = arg.node else {
                    continue;
                };
                if !place
                    .as_local()
                    .is_some_and(|l| matches!(self.mir.local_decls[l].ty.kind(), ty::FnPtr(..)))
                {
                    continue;
                }
                let Some(f) = self.function_input(call, i, md) else {
                    continue;
                };
                let mut options = proofs
                    .iter()
                    .enumerate()
                    .filter_map(|(i, p)| {
                        if p.execution.pointer_input.is_some() {
                            return None;
                        }
                        if p.capture().is_some() {
                            return Some((3, i, Some(self.captured_argument(&f, p, md)?)));
                        }
                        if !conversion::eligible(p) {
                            return None;
                        }
                        Some((self.function_mark(&f, p)?, i, None))
                    })
                    .collect::<Vec<_>>();
                options.sort_by_key(|&(rank, i, _)| (rank, i));
                for (_, i, peer) in options {
                    let function = Box::new(Function { peer, ..f.clone() });
                    if attach(&mut proofs[i], PointerInput::Function { function }) {
                        break;
                    }
                }
            }
        }
    }
}
