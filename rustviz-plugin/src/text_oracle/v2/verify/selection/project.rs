//! Project an anonymous Index or IndexMut return back to a place.
//! Each pair in the path consists of a receiver reborrow and its
//! overloaded call. The next pair must take its entire receiver
//! from the preceding return.
use super::*;
use crate::row_space::RowOf;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Access {
    Write,
    Reference(Location),
    Binding(Location),
    Receiver,
}

pub(super) struct Indexed {
    local: Local,
    root: String,
    pub(super) dest: Named,
    pub(super) route: Vec<Location>,
}

impl<'tcx> Compiler<'_, 'tcx> {
    // When an indexed temporary is extended by a let, the receiver
    // can be a call result. Quote only the call that made this exact
    // temporary, with no variable arguments or receiver adjustments.
    fn temporary_base(
        &self,
        base: Place<'tcx>,
        issue: Location,
        span: rustc_span::Span,
    ) -> Option<String> {
        let local = base.as_local()?;
        let made = self.prior(base, issue)?;
        let TerminatorKind::Call {
            func,
            args,
            destination,
            target: Some(next),
            call_source: CallSource::Normal,
            ..
        } = self.term(made)?
        else {
            return None;
        };
        func.const_fn_def()?;
        if destination.as_local() != Some(local)
            || !self.real_edge(made, next.start_location())
            || self.prev.get(&next.start_location())?.as_slice() != [made]
            || !self.mir.source_info(made).span.source_equal(span)
            || args.iter().any(|a| !matches!(a.node, Operand::Constant(_)))
        {
            return None;
        }
        self.run(next.start_location(), issue)?;
        let name = self.tcx.sess.source_map().span_to_snippet(span).ok()?;
        (name.len() <= 40
            && name
                .chars()
                .all(|c| c.is_alphanumeric() || "_:()\"".contains(c)))
        .then_some(name)
    }

    pub(super) fn indexed_target(
        &self,
        p: Place<'tcx>,
        at: Location,
        access: Access,
    ) -> Option<Indexed> {
        let mut result = p.local;
        let mut read = at;
        let mut chain = vec![];
        let mut visited = BTreeSet::new();
        if !matches!(p.projection.first(), Some(ProjectionElem::Deref)) {
            return None;
        }
        let (local, root) = loop {
            if !visited.insert(result) {
                return None;
            }
            let call = self.prior_value(Place::from(result), read, true)?;
            let TerminatorKind::Call {
                func,
                args,
                destination,
                target: Some(next),
                call_source: CallSource::OverloadedOperator,
                ..
            } = self.term(call)?
            else {
                return None;
            };
            let (def, types) = func.const_fn_def()?;
            let [ptr, key] = args.as_ref() else {
                return None;
            };
            if destination.as_local() != Some(result)
                || !self.real_edge(call, next.start_location())
                || self.prev.get(&next.start_location())?.as_slice() != [call]
            {
                return None;
            }
            self.run(next.start_location(), read)?;
            let input = ptr.node.place()?;
            let &[issue] = self.definitions.get(&input.as_local()?)?.as_slice() else {
                return None;
            };
            let (lhs, Rvalue::Ref(_, kind, base)) = self.assignment(issue)? else {
                return None;
            };
            let lang = self.tcx.lang_items();
            let trait_id = match kind {
                BorrowKind::Mut { .. } => lang.index_mut_trait()?,
                BorrowKind::Shared if access != Access::Write => lang.index_trait()?,
                _ => return None,
            };
            let ty = base.ty(self.mir, self.tcx).ty;
            if *lhs != input
                || self.consumer(issue, input) != Some(call)
                || self.tcx.trait_of_assoc(def)? != trait_id
                || self.tcx.erase_and_anonymize_regions(types.type_at(0))
                    != self.tcx.erase_and_anonymize_regions(ty)
            {
                return None;
            }
            // The trait is open. Its presence alone does not establish
            // that the returned reference points into this collection.
            let vector = ty
                .ty_adt_def()
                .is_some_and(|d| self.tcx.is_diagnostic_item(rustc_span::sym::Vec, d.did()));
            let (index, spelling) = match access {
                Access::Write => {
                    if !vector
                        || !matches!(base.projection.as_slice(), [] | [ProjectionElem::Deref])
                    {
                        return None;
                    }
                    (self.index_operand(&key.node, call)?, None)
                }
                Access::Reference(_) | Access::Binding(_) | Access::Receiver => {
                    if !vector
                        && !matches!(ty.kind(), ty::Str | ty::Slice(_) | ty::Array(..))
                        && !ty.ty_adt_def().is_some_and(|d| {
                            self.tcx.is_lang_item(d.did(), rustc_hir::LangItem::String)
                        })
                    {
                        return None;
                    }
                    // Rustc marks even a written `..` as RangeExpr
                    // desugaring. Accept exactly that lowering on the
                    // original operand, with all bounds checked below.
                    if [ptr.span, self.mir.source_info(call).span]
                        .iter()
                        .any(|s| s.is_dummy() || s.from_expansion())
                        || key.span.is_dummy()
                        || (key.span.from_expansion()
                            && (!key
                                .span
                                .is_desugaring(rustc_span::DesugaringKind::RangeExpr)
                                || !key.span.source_equal(key.span.source_callsite())))
                    {
                        return None;
                    }
                    let map = self.tcx.sess.source_map();
                    let key_name = if let Some(name) = self.index_key(&key.node, call) {
                        if map.span_to_snippet(key.span).ok()? != name {
                            return None;
                        }
                        name
                    } else if matches!(access, Access::Binding(_))
                        && chain.is_empty()
                        && vector
                        && self.names.contains_key(&base.local)
                        && matches!(base.projection.as_slice(), [] | [ProjectionElem::Deref])
                    {
                        self.counter_copy(&key.node, key.span, call)?;
                        "…".into()
                    } else {
                        return None;
                    };
                    (key_name, Some(map.span_to_snippet(ptr.span).ok()?))
                }
            };
            chain.push((issue, call, index, spelling));
            if self.names.contains_key(&base.local) {
                if self.stable_collection(base.local, issue).is_none() {
                    match access {
                        Access::Reference(store) | Access::Binding(store) => {
                            self.owned_at_receipt(base.as_local()?, issue, store)?;
                        }
                        // Name the binding borrowed for this operator.
                        // Its value need not have come from one earlier
                        // assignment. The receiver proof checks the
                        // borrow through the entire method call.
                        Access::Receiver
                            if vector
                                && base.as_local().is_some()
                                && !self.shadowed.contains(&base.local)
                                && !self.exposed.contains(&base.local) => {}
                        _ => return None,
                    }
                }
                if !base
                    .projection
                    .iter()
                    .all(|x| matches!(x, ProjectionElem::Deref | ProjectionElem::Field(..)))
                {
                    return None;
                }
                let name = self.named(*base)?.name;
                break (base.local, name.trim_start_matches('*').to_owned());
            }
            if access != Access::Write && base.as_local().is_some() {
                break (base.local, self.temporary_base(*base, issue, ptr.span)?);
            }
            if base.projection.as_slice() != [ProjectionElem::Deref]
                && !(access != Access::Write
                    && matches!(kind, BorrowKind::Shared)
                    && self.through_shared_reference(*base))
            {
                return None;
            }
            result = base.local;
            read = issue;
        };
        let mut label = root.clone();
        let mut route = vec![];
        for (issue, call, key, spelling) in chain.into_iter().rev() {
            if spelling.as_ref().is_some_and(|base| base != &label) {
                return None;
            }
            label.push_str(&format!("[{key}]"));
            if (access == Access::Write && self.operator_expression(call)? != label)
                || label.len() > 48
            {
                return None;
            }
            route.extend([issue, call]);
        }
        let dest = self.name_projection(p, 1, label)?;
        Some(Indexed {
            local,
            root,
            dest,
            route,
        })
    }

    pub(in super::super) fn indexed_writes(
        &self,
        w: &Unplaced,
        extra: &mut marks::Extra<'_>,
        out: &mut Vec<Proven>,
    ) {
        if w.detached.is_some() {
            return;
        }
        let mut dots = BTreeMap::new();
        for &at in &self.reachable {
            let Some((p, _)) = self.assignment(at) else {
                continue;
            };
            let [ProjectionElem::Deref, rest @ ..] = p.projection.as_slice() else {
                continue;
            };
            if self.mir[at.block].is_cleanup
                || self.mir.source_info(at).span.from_expansion()
                || !rest
                    .iter()
                    .all(|e| matches!(e, ProjectionElem::Deref | ProjectionElem::Field(..)))
                || !p.ty(self.mir, self.tcx).ty.is_integral()
                || self.names.contains_key(&p.local)
                || self.indirect_write(at).is_some()
                || self.referent_write(at).is_some()
            {
                continue;
            }
            let Some(indexed) = self.indexed_target(*p, at, Access::Write) else {
                continue;
            };
            if out.iter().any(|q| {
                matches!(q.domain.witness, MarkWitness::Point(Cut::At(x)) | MarkWitness::Edge(x, _) if x == at)
                    && matches!(&q.fact, Fact::WriteThrough { dest, .. } | Fact::Store { dest, .. }
                        if dest.id == indexed.dest.id)
            }) {
                continue;
            }
            let row = self.tcx.row_of(self.mir.source_info(at).span).0;
            if let Some(&(_, y)) = extra.rows.get(&row) {
                dots.entry((indexed.local, y))
                    .or_insert_with(Vec::new)
                    .push((at, row, indexed));
            }
        }
        for ((local, y), group) in dots {
            // Layout veto only. The identity, expression and complete
            // route of each write are already proved. The dot sorter
            // can interleave several writes with their releases only
            // on one uninterrupted visit. A different borrow on the
            // same physical dot can introduce an unsortable interval.
            let steps = self.run_through(group[0].0);
            if !group
                .iter()
                .all(|(at, _, p)| steps.contains_key(at) && steps.contains_key(&p.route[0]))
            {
                continue;
            }
            let other_borrow = |&issue: &Location| {
                let Some((_, Rvalue::Ref(_, _, base))) = self.assignment(issue) else {
                    return false;
                };
                let row = self.tcx.row_of(self.mir.source_info(issue).span).0;
                base.local == local
                    && !self.mir[issue.block].is_cleanup
                    && extra.rows.get(&row).is_some_and(|&(_, h)| h == y)
                    && !group.iter().any(|(_, _, p)| p.route[0] == issue)
            };
            if self
                .uses
                .touches
                .get(&local)
                .is_some_and(|uses| uses.iter().any(other_borrow))
            {
                continue;
            }
            for (at, row, indexed) in group {
                let Indexed {
                    root,
                    dest,
                    mut route,
                    ..
                } = indexed;
                route.push(at);
                let Some(node) = extra.reserve(
                    w.base.body.def_index(),
                    at,
                    row,
                    "dot",
                    "write_through_ref",
                    root,
                ) else {
                    continue;
                };
                let mut domain = w.base.clone();
                domain.mark = MarkRef::Operand(at);
                domain.witness = MarkWitness::Point(Cut::At(at));
                let arm = self.branch(at);
                let evidence = route
                    .iter()
                    .map(|&step| format!("{step:?} {}", self.raw.mir.steps[&loc(step)].stmt))
                    .collect::<Vec<_>>()
                    .join(" → ");
                out.push(Proven {
                    // A dot may also carry an End on the store's
                    // outgoing edge. Compare the two cuts only when
                    // they are on the same compiler-proven visit.
                    execution: Execution {
                        write_steps: self.run_through(at),
                        ..Default::default()
                    },
                    node,
                    domain,
                    fact: Fact::WriteThrough {
                        dest,
                        closure: None,
                    },
                    evidence,
                    route,
                    order: (0, 0, 0),
                    arm,
                    cue: arm.and_then(|(x, y)| self.cue(x, y)),
                    context: vec![Cut::At(at)],
                    both: None,
                    expansion: None,
                    capture: None,
                    departure: None,
                    last_read: None,
                    approach: None,
                    contrast: None,
                });
            }
        }
    }
}
