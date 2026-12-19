//! A receipt is a new reference. Derive its target by following every
//! intermediate dereference back to the actual indexing operation.
use super::{project::Access, *};

impl<'tcx> Compiler<'_, 'tcx> {
    pub(super) fn indexed_receipt(&self, p: &Proven) -> Option<String> {
        let (dest, store, expected) = match (&p.fact, &p.domain.witness) {
            (
                Fact::Result {
                    dest,
                    via: ResultPath::Selection(s),
                    ..
                },
                MarkWitness::Edge(a, b),
            ) if s.operation == ProjectionCall::Index
                && s.reborrow
                && *a == s.call
                && *b == s.normal
                && dest.id.local == RETURN_PLACE =>
            {
                (dest, s.store, Some((s.call, &s.selected)))
            }
            (
                Fact::Store {
                    dest,
                    origin: None,
                    stored: None,
                    iterator: false,
                },
                MarkWitness::Point(Cut::At(at)),
            ) => (dest, *at, None),
            (Fact::Handoff { delivery }, MarkWitness::Point(Cut::At(at))) => {
                let Recipient::Binding { root, dest } = &delivery.destination else {
                    return None;
                };
                let ItemOrigin::Borrow { source, issue, .. } = &delivery.origin else {
                    return None;
                };
                if root.local != RETURN_PLACE
                    || *root != dest.id
                    || issue != at
                    || delivery.source_side
                    || !delivery.components.is_empty()
                {
                    return None;
                }
                match &delivery.parcel {
                    Some(Parcel::Static {
                        address,
                        slice: false,
                        ..
                    }) => {
                        return self.static_element_reborrow(delivery, source, address, *at);
                    }
                    Some(Parcel::ReturnBorrow { via, .. }) => {
                        (dest, *at, Some((*via.last()?, &source.id)))
                    }
                    _ => return None,
                }
            }
            _ => return None,
        };
        let mutable = match dest.ty {
            Category::SharedRef => false,
            Category::MutRef => true,
            _ => return None,
        };
        if !dest.id.projection.is_empty()
            || self.shadowed.contains(&dest.id.local)
            || !self.reachable.contains(&store)
            || self.mir[store.block].is_cleanup
        {
            return None;
        }
        let mut slot = dest.id.local;
        let mut at = store;
        let mut seen = BTreeSet::new();
        while seen.insert(slot) {
            let (lhs, Rvalue::Ref(_, kind, q)) = self.assignment(at)? else {
                return None;
            };
            // A returned field is borrowed from the operator result,
            // then reborrowed into _0. Do not describe the field
            // itself as the reference that the operator returned.
            let field = at != store
                && matches!(p.fact(), Fact::Handoff { .. })
                && matches!(
                    q.projection.as_slice(),
                    [ProjectionElem::Deref, ProjectionElem::Field(..)]
                );
            if lhs.as_local() != Some(slot)
                || (!field && q.projection[..] != [ProjectionElem::Deref])
                || self.mir.source_info(at).span.from_expansion()
                || !matches!(self.mir.local_decls[q.local].ty.kind(),ty::Ref(_,_,m) if m.is_mut() == mutable)
            {
                return None;
            }
            match kind {
                BorrowKind::Shared if !mutable => {}
                BorrowKind::Mut {
                    kind: MutBorrowKind::Default,
                } if mutable => {
                    // A mutable region must be the one issued here.
                    let &id = self.issues.get(&at)?;
                    let (&start, loan) = self.bwf.borrow_set.location_map().get_index(id)?;
                    if start != at
                        || !self.raw.issued.contains(&(id as u32, loc(at)))
                        || loan.borrowed_place() != *q
                        || loan.assigned_place() != *lhs
                    {
                        return None;
                    }
                }
                _ => return None,
            }
            let def = self.prior_value(Place::from(q.local), at, true)?;
            if self.term(def).is_some() {
                let access = if expected.is_none()
                    && dest.id.local != RETURN_PLACE
                    && self.mir.local_decls[dest.id.local].is_user_variable()
                {
                    Access::Binding(store)
                } else {
                    Access::Reference(store)
                };
                let target = self.indexed_target(*q, at, access)?;
                if expected
                    .is_some_and(|(call, selected)| call != def || *selected != target.dest.id)
                {
                    return None;
                }
                return Some(target.dest.name);
            }
            if field {
                return None;
            }
            self.run(def, at)?;
            slot = q.local;
            at = def;
        }
        None
    }

    // static_output has checked the local static's definition, its
    // address constant, every array bound and every Ref between the
    // indexed place and the delivery. Require an additional Ref into
    // _0 through a reference temporary. Reading the static pointer
    // directly, forwarding a reference and copying a value don't count.
    fn static_element_reborrow(
        &self,
        delivery: &Delivery,
        source: &Named,
        address: &PlaceId,
        at: Location,
    ) -> Option<String> {
        use crate::facts::EndProjection as P;
        let [P::Deref, keys @ ..] = source.id.projection.as_slice() else {
            return None;
        };
        let (lhs, Rvalue::Ref(_, kind, p)) = self.assignment(at)? else {
            return None;
        };
        if keys.is_empty()
            || !keys.iter().all(|k| matches!(k, P::Index(_)))
            || *address != PlaceId::local(source.id.local)
            || delivery.read != at
            || lhs.as_local() != Some(RETURN_PLACE)
            || self.mir.source_info(at).span.from_expansion()
            || p.local == address.local
            || p.projection[..] != [ProjectionElem::Deref]
            || delivery.input.as_ref()? != &PlaceId::new(self.tcx, *p)
            || !self.mir.local_decls[p.local].ty.is_ref()
        {
            return None;
        }
        let prior = self.prior(Place::from(p.local), at)?;
        let (tmp, Rvalue::Ref(_, parent, _)) = self.assignment(prior)? else {
            return None;
        };
        (tmp.as_local() == Some(p.local) && kind == parent).then(|| source.name.clone())
    }

    // Here the claim is about the receipt itself, never the end of
    // the loan or the value of a reference after it is repointed.
    // A later move and whole assignment to an owned collection need
    // not obscure the earlier, single reaching definition.
    pub(super) fn owned_at_receipt(
        &self,
        local: Local,
        issue: Location,
        store: Location,
    ) -> Option<()> {
        let decl = &self.mir.local_decls[local];
        if !decl.is_user_variable()
            || decl.ty.is_ref()
            || self.shadowed.contains(&local)
            || self.exposed.contains(&local)
            || local.index() <= self.mir.arg_count
        {
            return None;
        }
        self.run(issue, store)?;
        let dom = self.mir.basic_blocks.dominators();
        let mut made = None;
        for &def in self.definitions.get(&local)? {
            if self.mir[def.block].is_cleanup || !self.reachable.contains(&def) {
                continue;
            }
            if def != issue && def.dominates(issue, dom) {
                if made.replace(def).is_some() {
                    return None;
                }
            } else if def == store || !store.dominates(def, dom) {
                return None;
            }
        }
        // Dominance alone would allow a later reassignment to
        // reach this same issue again across a loop backedge.
        let made = made?;
        let mut pending = vec![issue];
        let mut seen = BTreeSet::new();
        while let Some(point) = pending.pop() {
            if point == store || point == START_BLOCK.start_location() {
                return None;
            }
            if point != made && seen.insert(point) {
                for &prev in self.prev.get(&point)? {
                    if self.real_edge(prev, point) {
                        pending.push(prev);
                    }
                }
            }
        }
        Some(())
    }

    // In rows: &Vec<&Vec<T>>, Index returns &&Vec<T>. The next
    // receiver comes from **result. It borrows the inner Vec, not
    // the reference in the slot. Do not infer a lifetime relation.
    pub(super) fn through_shared_reference(&self, p: Place<'tcx>) -> bool {
        if p.projection[..] != [ProjectionElem::Deref, ProjectionElem::Deref] {
            return false;
        }
        let ty::Ref(_, elem, m) = *self.mir.local_decls[p.local].ty.kind() else {
            return false;
        };
        !m.is_mut() && matches!(elem.kind(), ty::Ref(_, _, mode) if !mode.is_mut())
    }

    pub(super) fn inner_receiver(
        &self,
        first: Location,
    ) -> Option<(Location, Place<'tcx>, Location, String)> {
        let TerminatorKind::Call {
            destination,
            target: Some(next),
            ..
        } = self.term(first)?
        else {
            return None;
        };
        let reborrow = next.start_location();
        let (arg, Rvalue::Ref(_, BorrowKind::Shared, base)) = self.assignment(reborrow)? else {
            return None;
        };
        if destination.as_local() != Some(base.local) || !self.through_shared_reference(*base) {
            return None;
        }
        let second = self.consumer(reborrow, *arg)?;
        let TerminatorKind::Call {
            destination: inner, ..
        } = self.term(second)?
        else {
            return None;
        };
        let (read, _, true) = self.projected_use(*inner, second)? else {
            return None;
        };
        let (_, Rvalue::Ref(_, BorrowKind::Shared, target)) = self.assignment(read)? else {
            return None;
        };
        let all = self.indexed_target(*target, read, Access::Reference(read))?;
        let [_, a, b, c] = all.route.as_slice() else {
            return None;
        };
        if (*a, *b, *c) != (first, reborrow, second) {
            return None;
        }
        let outer = self.indexed_target(*base, reborrow, Access::Reference(reborrow))?;
        Some((reborrow, *arg, second, outer.dest.name))
    }

    pub(in super::super) fn indexed_deref_input(
        &self,
        item: Place<'tcx>,
        at: Location,
        call: Location,
    ) -> Option<String> {
        let target = self.indexed_target(item, at, Access::Reference(at))?;
        (target.route.last() == Some(&call) && target.dest.id == PlaceId::new(self.tcx, item))
            .then_some(target.dest.name)
    }

    // let r: &str = &v[i] with String elements first borrows the
    // selected String. The reference reborrowed by r is actually the
    // *result of Deref*, not the result of Index. Check both calls and
    // all anonymous references on the linear visit between them.
    pub(super) fn indexed_str_adjustment(&self, p: &Proven) -> Option<Adjustment> {
        use rustc_hir::LangItem;
        let Fact::Store {
            dest,
            origin: None,
            stored: None,
            iterator: false,
        } = &p.fact
        else {
            return None;
        };
        let MarkWitness::Point(Cut::At(store)) = p.domain.witness else {
            return None;
        };
        if !dest.id.projection.is_empty()
            || dest.ty != Category::SharedRef
            || self.shadowed.contains(&dest.id.local)
            || !self.reachable.contains(&store)
            || self.mir[store.block].is_cleanup
        {
            return None;
        }
        let reborrow = |at: Location, holder: Local| {
            let (dst, Rvalue::Ref(_, BorrowKind::Shared, src)) = self.assignment(at)? else {
                return None;
            };
            if dst.as_local() != Some(holder)
                || src.projection[..] != [ProjectionElem::Deref]
                || self.mir.source_info(at).span.from_expansion()
            {
                return None;
            }
            let from = self.prior_value(Place::from(src.local), at, true)?;
            self.run(from, at)?;
            Some((*src, from))
        };
        let (slice, deref) = reborrow(store, dest.id.local)?;
        let TerminatorKind::Call {
            call_source: CallSource::OverloadedOperator,
            func,
            args,
            destination,
            target: Some(next),
            ..
        } = self.term(deref)?
        else {
            return None;
        };
        let [arg] = &args[..] else { return None };
        let input = arg.node.place()?;
        let ty::Ref(_, base, m) = *input.ty(self.mir, self.tcx).ty.kind() else {
            return None;
        };
        let ty::Ref(_, out, n) = *destination.ty(self.mir, self.tcx).ty.kind() else {
            return None;
        };
        if m.is_mut()
            || n.is_mut()
            || !matches!(out.kind(), ty::Str)
            || !self
                .tcx
                .is_lang_item(base.ty_adt_def()?.did(), LangItem::String)
            || !self.tcx.is_lang_item(
                self.tcx.trait_of_assoc(func.const_fn_def()?.0)?,
                LangItem::Deref,
            )
            || destination.as_local() != Some(slice.local)
            || store != next.start_location()
            || self.mir.source_info(deref).span.from_expansion()
        {
            return None;
        }
        let last = self.prior_value(input, deref, true)?;
        self.run(last, deref)?;
        let (middle, first) = reborrow(last, input.as_local()?)?;
        let (item, op) = reborrow(first, middle.local)?;
        let target = self.indexed_target(item, first, Access::Reference(store))?;
        if target.route.last() != Some(&op) || target.dest.ty != Category::Value {
            return None;
        }
        Some(Adjustment {
            input: PlaceId::new(self.tcx, input),
            result: PlaceId::new(self.tcx, *destination),
            standard: true,
            slice_owner: Some(target.dest),
        })
    }
}
