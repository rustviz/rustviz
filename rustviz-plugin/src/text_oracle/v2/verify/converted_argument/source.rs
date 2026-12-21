//! Tie the MIR chain to one written argument and an existing proof
//! on the same visit. Source text is used only for its spelling.
use super::*;
use crate::row_space::RowOf;
use rustc_hir::{ByRef, Expr, ExprKind, Node, PatKind, def::Res};

enum Anchor {
    Borrow,
    Element {
        read: Location,
        source: PlaceId,
        aggregate: Location,
    },
    Promoted(Location),
}

impl<'tcx> Compiler<'_, 'tcx> {
    // The source snippet names the same declaration as this MIR
    // place, even if two identifiers in the body have the same text.
    fn converted_binding(&self, place: Place<'tcx>, expr: &Expr<'_>) -> Option<PlaceId> {
        let ExprKind::Path(ref path) = expr.kind else {
            return None;
        };
        let owner = self.mir.source.def_id().as_local()?;
        let Res::Local(id) = self.tcx.typeck(owner).qpath_res(path, expr.hir_id) else {
            return None;
        };
        let local = place.as_local()?;
        let decl = self.mir.local_decls[local].source_info.span;
        if expr.span.from_expansion() || !decl.contains(self.tcx.hir_span(id)) {
            return None;
        }
        Some(self.named(place)?.id)
    }

    fn converted_source(&self, input: &Input<'tcx>, value: &Expr<'_>) -> Option<Anchor> {
        let p = input.source;
        match value.kind {
            ExprKind::Path(_) => {
                self.converted_binding(p, value)?;
                Some(Anchor::Borrow)
            }
            ExprKind::Array(elements) if input.view == View::Slice && !input.mutable => {
                let def = self.prior(Place::from(p.local), input.issue)?;
                let (dest, rv) = self.assignment(def)?;
                if def.block != input.issue.block || dest.as_local() != Some(p.local) {
                    return None;
                }
                match rv {
                    // In a promotion, the address operator borrows
                    // through the constant reference supplied by rustc.
                    Rvalue::Use(Operand::Constant(c)) => {
                        let Const::Unevaluated(u, _) = c.const_ else {
                            return None;
                        };
                        (p.projection.as_slice() == [ProjectionElem::Deref]
                            && u.promoted.is_some()
                            && u.def == self.mir.source.def_id()
                            && elements.iter().all(|e| matches!(e.kind, ExprKind::Lit(_))))
                        .then_some(Anchor::Promoted(def))
                    }
                    // An array containing a local can have a mark for
                    // that element. Resolve its actual aggregate index.
                    Rvalue::Aggregate(kind, values)
                        if matches!(**kind, AggregateKind::Array(_))
                            && p.as_local().is_some()
                            && self.mir.source_info(def).span == value.span
                            && values.len() == elements.len() =>
                    {
                        let mut copied = None;
                        for (op, expr) in values.iter().zip(elements) {
                            match (op, expr.kind) {
                                (Operand::Constant(_), ExprKind::Lit(_)) => {}
                                (Operand::Move(place), ExprKind::Path(_)) if copied.is_none() => {
                                    let read = self.prior(*place, def)?;
                                    let (slot, Rvalue::Use(Operand::Copy(from))) =
                                        self.assignment(read)?
                                    else {
                                        return None;
                                    };
                                    if slot != place
                                        || self.mir.source_info(read).span != expr.span
                                        || self.consumer(read, *place) != Some(def)
                                        || self
                                            .tcx
                                            .sess
                                            .source_map()
                                            .span_to_snippet(expr.span)
                                            .ok()?
                                            != self.named(*from)?.name
                                    {
                                        return None;
                                    }
                                    copied = Some(Anchor::Element {
                                        read,
                                        source: self.converted_binding(*from, expr)?,
                                        aggregate: def,
                                    });
                                }
                                _ => return None,
                            }
                        }
                        copied
                    }
                    _ => None,
                }
            }
            _ => None,
        }
    }

    fn converted_mark(
        &self,
        proof: &Proven,
        input: &Input<'tcx>,
        anchor: &Anchor,
        name: &str,
    ) -> bool {
        if proof.capture.is_some()
            || proof.cue.is_some()
            || proof.arm.is_some()
            || proof.expansion.is_some()
            || proof.execution.poll.is_some()
            || proof.execution.pointer_input.is_some()
            || proof.execution.phrase.is_some()
            || proof.execution.joined.is_some()
        {
            return false;
        }
        let call = input.call;
        let Some(TerminatorKind::Call {
            destination,
            target: Some(target),
            ..
        }) = self.term(call)
        else {
            return false;
        };
        let result = PlaceId::new(self.tcx, *destination);
        match (anchor, proof.fact(), &proof.domain.witness) {
            (
                Anchor::Borrow,
                Fact::Borrow {
                    loan,
                    to: None,
                    formatting: None,
                    usage: None,
                },
                MarkWitness::Point(Cut::At(at)),
            ) => {
                *at == input.issue
                    && proof.route.is_empty()
                    && self.at_issue(*at).as_ref() == Some(loan)
                    && loan.source.id == PlaceId::new(self.tcx, input.source)
            }
            (
                Anchor::Element { read, source, .. },
                Fact::Copy {
                    source: named,
                    to: Destination::Unspecified,
                    operand: 0,
                },
                MarkWitness::Point(Cut::At(at)),
            ) => at == read && proof.route.is_empty() && *source == named.id,
            (
                Anchor::Promoted(_),
                Fact::MacroInput {
                    producer: Some(producer),
                    source_call,
                    loan,
                    purpose: MacroUse::Formatting,
                    ..
                },
                _,
            ) => producer == name && source_call == &[call] && loan.source.id == result,
            (Anchor::Promoted(_), Fact::Handoff { delivery }, _)
                if matches!(delivery.parcel, Some(Parcel::Formatting { .. })) =>
            {
                let ItemOrigin::Borrow {
                    issue,
                    source,
                    kind: LoanKind::Shared,
                    ..
                } = &delivery.origin
                else {
                    return false;
                };
                source.id == result
                    && self.prior(*destination, *issue) == Some(call)
                    && self.run(call, *issue).is_some()
            }
            (
                Anchor::Promoted(_),
                Fact::Result {
                    dest,
                    callee,
                    via: ResultPath::Temporary,
                },
                MarkWitness::Edge(at, next),
            ) => {
                *at == call
                    && *next == target.start_location()
                    && self.real_edge(call, *next)
                    && proof.route == [call]
                    && callee == name
                    && dest.id == result
            }
            _ => false,
        }
    }

    pub(super) fn converted_argument_anchor(
        &self,
        input: &Input<'tcx>,
        proofs: &[Proven],
    ) -> Option<(usize, Conversion, [Option<Location>; 2])> {
        let call = input.call;
        let TerminatorKind::Call { func, args, .. } = self.term(call)? else {
            return None;
        };
        let fun = self.written_function(call)?;
        let Node::Expr(expr) = self.tcx.parent_hir_node(fun.hir_id) else {
            return None;
        };
        let ExprKind::Call(callee, values) = expr.kind else {
            return None;
        };
        let arg = values.get(input.position)?;
        let typeck = self.tcx.typeck(self.mir.source.def_id().as_local()?);
        let erase = |ty| self.tcx.erase_and_anonymize_regions(ty);
        let (address, as_type) = match (arg.kind, input.delivery) {
            (ExprKind::Cast(inner, ty), Delivery::Reborrow | Delivery::Lifetime) => {
                let (_, Rvalue::Cast(_, _, target)) = self.assignment(input.cast)? else {
                    return None;
                };
                if ty.span.from_expansion() || erase(typeck.expr_ty(arg)) != erase(*target) {
                    return None;
                }
                (inner, Some(ty.span))
            }
            (_, Delivery::Direct) => (arg, None),
            _ => return None,
        };
        let ExprKind::AddrOf(rustc_hir::BorrowKind::Ref, mode, value) = address.kind else {
            return None;
        };
        let (def, _) = func.const_fn_def()?;
        let name = self.written_path(call, def)?;
        // This is the binding of the complete parameter. A component
        // of a destructuring pattern cannot name the whole argument.
        let body = self.tcx.hir_maybe_body_owned_by(def.as_local()?)?;
        let pat = body.params.get(input.position)?.pat;
        let PatKind::Binding(binding_mode, _, ident, None) = pat.kind else {
            return None;
        };
        if body.params.len() != args.len()
            || !matches!(binding_mode.0, ByRef::No)
            || ident.span.from_expansion()
            || ident.span.is_dummy()
        {
            return None;
        }
        let map = self.tcx.sess.source_map();
        let parameter = map.span_to_snippet(ident.span).ok()?;
        if parameter != ident.name.as_str() || parameter.len() > 32 {
            return None;
        }
        if name != self.callee(call, func)?
            || callee.hir_id != fun.hir_id
            || values.len() != args.len()
            || mode.is_mut() != input.mutable
            || arg.span != args[input.position].span
            || arg.span != self.mir.source_info(input.cast).span
            || input
                .after_cast
                .iter()
                .flatten()
                .any(|&at| arg.span != self.mir.source_info(at).span)
            || address.span != self.mir.source_info(input.issue).span
            || address.span != self.mir.source_info(input.adjustment).span
            || arg.span.from_expansion()
            || address.span.from_expansion()
            || value.span.from_expansion()
            || expr.span.from_expansion()
            || self.tcx.row_of(expr.span) != self.tcx.row_of(expr.span.shrink_to_hi())
            || erase(typeck.expr_ty_adjusted(arg))
                != erase(args[input.position].node.ty(self.mir, self.tcx))
        {
            return None;
        }
        let anchor = self.converted_source(input, value)?;
        let setup = match anchor {
            Anchor::Borrow => [None, None],
            Anchor::Promoted(def) => [Some(def), None],
            Anchor::Element {
                read, aggregate, ..
            } => [Some(read), Some(aggregate)],
        };
        let mut sites = proofs
            .iter()
            .enumerate()
            .filter(|(_, p)| self.converted_mark(p, input, &anchor, &name));
        let (i, proof) = sites.next()?;
        if sites.next().is_some() {
            return None;
        }
        // A dot may be labelled with a shadow subscript. Use that
        // same name throughout the borrow, conversion and release.
        let source = if let Fact::Borrow { loan, .. } = proof.fact() {
            let prefix = if input.mutable { "&mut " } else { "&" };
            format!("{prefix}{}", loan.source.name)
        } else {
            map.span_to_snippet(address.span).ok()?
        };
        let written_type = if let Some(span) = as_type {
            let name = map.span_to_snippet(span).ok()?;
            if name.len() > 48
                || !name.starts_with('&')
                || !name
                    .chars()
                    .all(|c| c.is_alphanumeric() || matches!(c, '&' | '_' | ' ' | '[' | ']' | ':'))
            {
                return None;
            }
            Some(name)
        } else {
            None
        };
        if source.len() > 48
            || !source.chars().all(|c| {
                c.is_alphanumeric() || matches!(c, '&' | '_' | ' ' | '[' | ']' | ',' | '"')
            })
        {
            return None;
        }
        Some((
            i,
            Conversion {
                source,
                view: input.view,
                mutable: input.mutable,
                written_type,
                callee: name,
                parameter,
                before_result: matches!(
                    proof.fact(),
                    Fact::MacroInput { .. } | Fact::Handoff { .. }
                ),
            },
            setup,
        ))
    }
}
