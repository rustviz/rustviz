//! What supplied the reference? No inference from the set of loans
//! that happen to end at the conversion. In particular a reborrow of
//! Index's result is distinct from the borrow of its receiver.
use super::*;
use rustc_hir::{Expr, ExprKind};

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub(in crate::text_oracle::v2) struct Conversion {
    pub site: Site,
    pub pointer: String,
    pub origin: Origin,
    pub anchor: Anchor,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub(in crate::text_oracle::v2) enum Origin {
    Field(Named),
    Held(Named),
    Guard {
        name: String,
        #[serde(serialize_with = "location")]
        issue: Location,
    },
    Result {
        name: String,
        #[serde(serialize_with = "location")]
        producer: Location,
        #[serde(serialize_with = "location")]
        normal: Location,
    },
    Borrow {
        source: Named,
        mutable: bool,
        #[serde(serialize_with = "location")]
        issue: Location,
        loan: usize,
    },
    Index {
        element: String,
        #[serde(serialize_with = "location")]
        receiver: Location,
        #[serde(serialize_with = "location")]
        operator: Location,
        #[serde(serialize_with = "location")]
        issue: Location,
        region: u32,
    },
    Static {
        name: String,
        item: u32,
        #[serde(serialize_with = "location")]
        address: Location,
        #[serde(serialize_with = "location")]
        issue: Location,
        region: u32,
    },
    StaticElement {
        name: String,
        item: u32,
        #[serde(serialize_with = "location")]
        address: Location,
        #[serde(serialize_with = "location")]
        index: Location,
    },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub(in crate::text_oracle::v2) enum Anchor {
    Direct,
    AtAddress,
    Producer,
    Receiver,
    BeforeBorrow(Site),
    FinalComparison {
        earlier: usize,
        fresh: usize,
        second: Site,
        initial: Option<initial::Initial>,
    },
    Together {
        first: Site,
        holder: Named,
    },
}

impl<'tcx> Compiler<'_, 'tcx> {
    fn pointer_static(
        &self,
        local: Local,
        at: Location,
        expr: &Expr<'tcx>,
    ) -> Option<(u32, Location, String)> {
        let LocalInfo::StaticRef {
            def_id,
            is_thread_local: false,
        } = *self.mir.local_decls[local].local_info()
        else {
            return None;
        };
        let ExprKind::Path(ref path) = expr.kind else {
            return None;
        };
        let owner = expr.hir_id.owner.def_id;
        if self
            .tcx
            .typeck(owner)
            .qpath_res(path, expr.hir_id)
            .opt_def_id()
            != Some(def_id)
            || self.tcx.is_mutable_static(def_id)
        {
            return None;
        }
        crate::facts::declared_static(self.tcx, def_id.as_local()?)?;
        let address = self.prior_value(Place::from(local), at, true)?;
        let (_, Rvalue::Use(Operand::Constant(c))) = self.assignment(address)? else {
            return None;
        };
        if c.check_static_ptr(self.tcx) != Some(def_id) {
            return None;
        }
        Some((
            def_id.index.as_u32(),
            address,
            self.pointer_spelling(expr.span)?,
        ))
    }

    fn reborrow_origin(
        &self,
        input: &Input<'tcx>,
        inner: &Expr<'tcx>,
        issue: Location,
        place: Place<'tcx>,
        region: u32,
    ) -> Option<Origin> {
        let site = &input.site;
        let points = self.raw.regions.get(&region)?;
        if place.projection.as_slice() != [ProjectionElem::Deref]
            || self.issues.contains_key(&issue)
            || !points.contains(&loc(issue))
            || !points.contains(&loc(site.address))
            || points.contains(&loc(site.after))
            || !self.real_edge(site.address, site.after)
            || !matches!(
                self.mir.local_decls[place.local].ty.kind(),
                ty::Ref(_, _, Mutability::Not)
            )
        {
            return None;
        }
        if let Some((item, address, name)) = self.pointer_static(place.local, issue, inner) {
            return Some(Origin::Static {
                name,
                item,
                address,
                issue,
                region,
            });
        }
        let ExprKind::Index(_, _, brackets) = inner.kind else {
            return None;
        };
        let operator = self.prior_value(Place::from(place.local), issue, true)?;
        let TerminatorKind::Call {
            func,
            args,
            destination,
            target: Some(normal),
            ..
        } = self.term(operator)?
        else {
            return None;
        };
        let lang = self.tcx.lang_items().index_trait()?;
        if self.tcx.trait_of_assoc(func.const_fn_def()?.0) != Some(lang)
            || destination.as_local() != Some(place.local)
            || args.len() != 2
            || !self.real_edge(operator, normal.start_location())
            || !self.mir.source_info(operator).span.source_equal(brackets)
        {
            return None;
        }
        self.run(operator, issue)?;
        let element = self.operator_expression(operator)?;
        if self.pointer_spelling(inner.span)? != element {
            return None;
        }
        let first = args[0].node.place()?;
        let receiver = self.prior(first, operator)?;
        let (dest, Rvalue::Ref(_, BorrowKind::Shared, _)) = self.assignment(receiver)? else {
            return None;
        };
        if *dest != first || self.consumer(receiver, first)? != operator {
            return None;
        }
        Some(Origin::Index {
            element,
            receiver,
            operator,
            issue,
            region,
        })
    }

    fn conversion_origin(&self, input: &Input<'tcx>) -> Option<Origin> {
        let at = input.site.address;
        let source = input.reference;
        let expr = input.expression;
        if let [ProjectionElem::Deref, ProjectionElem::Index(i)] = source.projection.as_slice() {
            let ExprKind::Index(base, _, _) = expr.kind else {
                return None;
            };
            let (item, address, root) = self.pointer_static(source.local, at, base)?;
            let index = self.prior(Place::from(*i), at)?;
            let (_, Rvalue::Use(Operand::Constant(c))) = self.assignment(index)? else {
                return None;
            };
            let n = c
                .const_
                .try_eval_target_usize(self.tcx, self.mir.typing_env(self.tcx))?;
            let ty::Ref(_, array, _) = *self.mir.local_decls[source.local].ty.kind() else {
                return None;
            };
            let ty::Array(_, len) = *array.kind() else {
                return None;
            };
            let name = format!("{root}[{n}]");
            if n >= len.try_to_target_usize(self.tcx)? || self.pointer_spelling(expr.span)? != name
            {
                return None;
            }
            return Some(Origin::StaticElement {
                name,
                item,
                address,
                index,
            });
        }
        if !source.projection.is_empty()
            && source
                .projection
                .iter()
                .all(|e| matches!(e, ProjectionElem::Field(..)))
            && matches!(expr.kind, ExprKind::Field(..))
        {
            let field = self.named(source)?;
            if self.pointer_spelling(expr.span)? != field.name {
                return None;
            }
            return Some(Origin::Field(field));
        }
        if self.mir.local_decls[source.local].is_ref_for_guard()
            && source.projection.as_slice() == [ProjectionElem::Deref]
        {
            let &[issue] = self.definitions.get(&source.local)?.as_slice() else {
                return None;
            };
            let (_, Rvalue::Ref(_, BorrowKind::Shared, base)) = self.assignment(issue)? else {
                return None;
            };
            let (slot, name) = self.guard_binding(issue, &PlaceId::new(self.tcx, *base))?;
            if slot.local != source.local || self.pointer_spelling(expr.span)? != name {
                return None;
            }
            self.run(issue, at)?;
            return Some(Origin::Guard { name, issue });
        }
        let local = source.as_local()?;
        if self.names.contains_key(&local) || self.mir.local_decls[local].is_user_variable() {
            // Reading a named input before an index operation or a branch
            // can be a last direct use. Keep that independently proved
            // statement and the earlier loan end, wherever it is shown.
            let name = self.named(source)?;
            if !input.comparison
                || at.block == input.site.call.block
                || !matches!(expr.kind, ExprKind::Path(..))
                || self.pointer_spelling(expr.span)? != name.name
            {
                return None;
            }
            return Some(Origin::Held(name));
        }
        let &[start] = self.definitions.get(&local)?.as_slice() else {
            return None;
        };
        if !self.mir.source_info(start).span.source_equal(expr.span)
            || self.mir.source_info(start).span.from_expansion()
        {
            return None;
        }
        if let Some(TerminatorKind::Call {
            func,
            call_source: CallSource::Normal,
            destination,
            target: Some(target),
            ..
        }) = self.term(start)
        {
            let normal = target.start_location();
            // If the conversion is the first statement on the normal
            // edge, no intervening instruction can replace the result.
            // In particular, an exposed *pointee* (as after swap)
            // does not expose this temporary. Require the unique
            // incoming edge below even in this immediate case.
            if *destination != source
                || !self.real_edge(start, normal)
                || normal != at && self.prior_value(source, at, true)? != start
            {
                return None;
            }
            self.run(start, at)?;
            let id = func.const_fn_def()?.0;
            let tcx = self.tcx.typeck(expr.hir_id.owner.def_id);
            match expr.kind {
                ExprKind::MethodCall(..) if tcx.type_dependent_def_id(expr.hir_id) == Some(id) => {}
                ExprKind::Call(fun, _)
                    if self.written_function(start)?.hir_id == fun.hir_id
                        && self.written_path(start, id).is_some() => {}
                _ => return None,
            }
            return Some(Origin::Result {
                name: self.pointer_spelling(expr.span)?,
                producer: start,
                normal,
            });
        }
        let ExprKind::AddrOf(rustc_hir::BorrowKind::Ref, mutability, inner) = expr.kind else {
            return None;
        };
        let (dest, Rvalue::Ref(r, kind, place)) = self.assignment(start)? else {
            return None;
        };
        let ty::ReVar(vid) = r.kind() else {
            return None;
        };
        let mutable = mutability.is_mut();
        if *dest != source
            || !self.independent_slot(local)
            || start.successor_within_block() != at
            || !self.real_edge(start, at)
            || !matches!(
                (mutable, kind),
                (false, BorrowKind::Shared)
                    | (
                        true,
                        BorrowKind::Mut {
                            kind: MutBorrowKind::Default
                        }
                    )
            )
        {
            return None;
        }
        if let Some(&loan) = self.issues.get(&start) {
            let source = self.named(*place)?;
            if self.pointer_spelling(inner.span)? != source.name {
                return None;
            }
            return Some(Origin::Borrow {
                source,
                mutable,
                issue: start,
                loan,
            });
        }
        if mutable {
            return None;
        }
        self.reborrow_origin(input, inner, start, *place, vid.as_u32())
    }

    pub(super) fn raw_type(&self, local: Local) -> Option<String> {
        let raw = self.mir.local_decls[local].ty;
        let ty::RawPtr(t, m) = *raw.kind() else {
            return None;
        };
        let name = if t
            .ty_adt_def()
            .is_some_and(|d| self.tcx.is_lang_item(d.did(), rustc_hir::LangItem::String))
        {
            "String".to_owned()
        } else {
            self.tcx.erase_and_anonymize_regions(t).to_string()
        };
        if name.len() > 48
            || !name
                .chars()
                .all(|c| c.is_alphanumeric() || "&[]_;: ".contains(c))
        {
            return None;
        }
        Some(format!(
            "*{} {name}",
            if m.is_mut() { "mut" } else { "const" }
        ))
    }
}

pub(super) fn eligible(p: &Proven) -> bool {
    p.contrast.is_none()
        && p.both.is_none()
        && p.departure.is_none()
        && p.capture.is_none()
        && p.execution.poll.is_none()
        && p.execution.phrase.is_none()
}

impl<'tcx> Compiler<'_, 'tcx> {
    // A long sequence of assertions can exceed the general limit on
    // conditions. Recover a single enum edge only if earlier control
    // flow converges on its test, except for proven assertion failures.
    // The least fixed point cannot use a cycle to establish its own exit.
    fn index_argument_cue(&self, p: &Proven, c: &Conversion) -> Option<Cue> {
        if p.cue.is_some() || !matches!(c.anchor, Anchor::Receiver) {
            return None;
        }
        let Origin::Index { receiver, .. } = c.origin else {
            return None;
        };
        let (split, leg) = p.arm?;
        for at in [receiver, c.site.address, c.site.call] {
            if self.branch(at) != p.arm {
                return None;
            }
        }
        let cue = self.cue(split, leg)?;
        if !matches!(
            cue,
            Cue::Enum {
                choice: Choice::Variant(_),
                ..
            }
        ) {
            return None;
        }
        let mut region = BTreeSet::from([split.block]);
        let mut work = vec![split.block];
        while let Some(bb) = work.pop() {
            if bb == START_BLOCK {
                return Some(cue);
            }
            let to = bb.start_location();
            for &from in self.prev.get(&to)? {
                if region.contains(&from.block) || !self.real_edge(from, to) {
                    continue;
                }
                if self
                    .next
                    .get(&from)?
                    .iter()
                    .all(|&n| !self.real_edge(from, n) || region.contains(&n.block))
                    || matches!(
                        self.passing_assertion(from, to),
                        Some(Cue::AssertSuccess { .. })
                    )
                {
                    region.insert(from.block);
                    work.push(from.block);
                }
            }
        }
        None
    }

    // The compiler can end several unrelated loans at the first
    // address. Prefer the end on the binding that is borrowed afresh
    // in the second position. This never identifies the referent of
    // the first operand. A preceding call could have replaced it.
    fn final_comparison(
        &self,
        input: &Input<'tcx>,
        old: &Loan,
        inputs: &BTreeMap<Location, Input<'tcx>>,
    ) -> Option<Anchor> {
        let a = &input.site;
        let ty::RawPtr(pointee, _) = *self.mir.local_decls[a.passed.local].ty.kind() else {
            return None;
        };
        if !input.comparison
            || a.argument != 1
            || !a.alternatives.is_empty()
            || !pointee.is_sized(self.tcx, self.mir.typing_env(self.tcx))
            || old.kind != LoanKind::Shared
        {
            return None;
        }
        let prior = old.index?;
        let (&start, data) = self.bwf.borrow_set.location_map().get_index(prior)?;
        if data.kind() != BorrowKind::Shared
            || PlaceId::new(self.tcx, data.borrowed_place()) != old.source.id
            || !self.ends(start, old, a.address, a.after)
        {
            return None;
        }
        let second = inputs
            .values()
            .find(|p| p.site.call == a.call && p.site.argument == 2)?;
        if !second.site.alternatives.is_empty() {
            return None;
        }
        let Origin::Borrow {
            issue,
            loan,
            mutable: false,
            source,
        } = self.conversion_origin(second)?
        else {
            return None;
        };
        if prior == loan || source.id != old.source.id || self.run(a.after, issue).is_none() {
            return None;
        }
        let (&when, fresh) = self.bwf.borrow_set.location_map().get_index(loan)?;
        if when != issue
            || fresh.kind() != BorrowKind::Shared
            || fresh.borrowed_place() != data.borrowed_place()
            || fresh.assigned_place() != second.reference
        {
            return None;
        }
        // Exclude even uses of the whole aggregate or any sibling.
        // StorageDead ends its storage, it does not read the value.
        let root = input.reference.local;
        let touches = self.uses.touches.get(&root)?;
        if !touches.contains(&a.address) {
            return None;
        }
        let mut seen = BTreeSet::new();
        let mut todo = vec![a.after];
        while let Some(at) = todo.pop() {
            if !seen.insert(at) {
                continue;
            }
            if touches.contains(&at) && !self.uses.storage.contains(&(root, at)) {
                return None;
            }
            if let Some(next) = self.next.get(&at) {
                todo.extend(next.iter().copied().filter(|&p| self.real_edge(at, p)));
            }
        }
        Some(Anchor::FinalComparison {
            earlier: prior,
            fresh: loan,
            second: second.site.clone(),
            initial: None,
        })
    }

    fn conversion_anchor(
        &self,
        input: &Input<'tcx>,
        origin: &Origin,
        p: &Proven,
        inputs: &BTreeMap<Location, Input<'tcx>>,
    ) -> Option<Anchor> {
        let site = &input.site;
        let at = site.address;
        if !eligible(p) {
            return None;
        }
        if matches!(origin, Origin::Static { .. } | Origin::StaticElement { .. }) {
            // The same call's other input can have the only visible
            // mark. Keep its exact last-use fact, including "current".
            let MarkWitness::Point(Cut::At(previous)) = p.domain.witness else {
                return None;
            };
            let peer = inputs.get(&previous)?;
            let first = &peer.site;
            if first.call != site.call
                || first.argument != 1
                || site.argument != 2
                || !input.comparison
                || !site.alternatives.is_empty()
                || !first.alternatives.is_empty()
                || peer.reference.as_local().is_none()
                || !matches!(peer.expression.kind, ExprKind::Path(..))
                || self.raw_type(first.passed.local)? != self.raw_type(site.passed.local)?
            {
                return None;
            }
            let holder = self.named(peer.reference)?;
            if self.pointer_spelling(peer.expression.span)? != holder.name {
                return None;
            }
            if p.execution.pointer_input.as_ref().is_some_and(|q|
                !matches!(q,PointerInput::Comparison{site:s,holder:Some(h)} if s==first && *h==holder)){return None}
            match p.fact() {
                Fact::DirectLimit {
                    holder: h,
                    exposed: false,
                    limit: ReferenceLimitKind::Current,
                    ..
                }
                | Fact::LastUse { holder: h, .. }
                    if *h == holder => {}
                _ => return None,
            }
            self.run(first.address, at)?;
            return Some(Anchor::Together {
                first: first.clone(),
                holder,
            });
        }
        if p.execution.pointer_input.is_some() {
            return None;
        }
        match (origin, p.fact(), &p.domain.witness) {
            (
                Origin::Held(from),
                Fact::LastUse { holder, .. }
                | Fact::DirectLimit {
                    holder,
                    limit: ReferenceLimitKind::Current,
                    ..
                },
                MarkWitness::Point(Cut::At(a)),
            ) if *a == at && holder == from => return Some(Anchor::Direct),
            (
                Origin::Borrow {
                    source,
                    mutable,
                    issue,
                    loan: index,
                },
                Fact::End { loan, .. },
                MarkWitness::Edge(a, b),
            ) if (*a, *b) == (at, site.after)
                && loan.index == Some(*index)
                && loan.source.id == source.id
                && loan.kind
                    == if *mutable {
                        LoanKind::Mutable
                    } else {
                        LoanKind::Shared
                    }
                && self.ends(*issue, loan, *a, *b)
                && self.real_edge(*a, *b) =>
            {
                return Some(Anchor::AtAddress)
            }
            (
                Origin::Index { receiver, .. },
                Fact::Borrow { loan, .. },
                MarkWitness::Point(Cut::At(start)),
            ) if start == receiver
                && self.issues.get(start) == loan.index.as_ref()
                && loan.index.is_some() =>
            {
                self.run(*start, at)?;
                return Some(Anchor::Receiver);
            }
            (Origin::Index { receiver, .. }, Fact::End { loan, .. }, MarkWitness::Edge(a, b))
                if (*a, *b) == (at, site.after)
                    && self.issues.get(receiver) == loan.index.as_ref()
                    && loan.index.is_some()
                    && self.ends(*receiver, loan, *a, *b) =>
            {
                return Some(Anchor::AtAddress)
            }
            (
                Origin::Result { producer, .. },
                Fact::Copy {
                    to: Destination::Call { .. },
                    ..
                }
                | Fact::Borrow {
                    to: Some(Destination::Call { .. }),
                    ..
                },
                _,
            ) if p.delivery() == Some(*producer) => return Some(Anchor::Producer),
            (
                Origin::Result { .. } | Origin::Field(_) | Origin::Guard { .. } | Origin::Held(_),
                Fact::End { loan, .. },
                MarkWitness::Edge(a, b),
            ) if (*a, *b) == (at, site.after) && loan.index.is_some() => {
                if matches!(origin, Origin::Field(_)) {
                    if let Some(pair) = self.final_comparison(input, loan, inputs) {
                        return Some(pair);
                    }
                }
                return Some(Anchor::AtAddress);
            }
            _ => {}
        }
        // Pair a first conversion with the *start* of the second
        // operand, never an unrelated end on that row. Both operands
        // and the uninterrupted visit between them must be proved.
        if !input.comparison
            || site.argument != 1
            || !matches!(
                origin,
                Origin::Field(_) | Origin::Guard { .. } | Origin::Result { .. }
            )
        {
            return None;
        }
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
        let other = inputs.get(&start.successor_within_block())?;
        if other.site.call != site.call
            || other.site.argument != 2
            || !other.site.alternatives.is_empty()
            || self.issues.get(&start) != Some(&loan.index?)
            || loan.kind != LoanKind::Shared
        {
            return None;
        }
        let (dest, Rvalue::Ref(_, BorrowKind::Shared, place)) = self.assignment(start)? else {
            return None;
        };
        if *dest != other.reference
            || PlaceId::new(self.tcx, *place) != loan.source.id
            || self.prior(*dest, other.site.address)? != start
            || !self
                .mir
                .source_info(start)
                .span
                .source_equal(other.expression.span)
            || !self.ends(start, loan, other.site.address, other.site.after)
        {
            return None;
        }
        self.run(at, start)?;
        Some(Anchor::BeforeBorrow(other.site.clone()))
    }

    pub(in super::super) fn describe_conversions(
        &self,
        proofs: &mut [Proven],
        inputs: &BTreeMap<Location, Input<'tcx>>,
        md: &MoveData<'tcx>,
    ) {
        // A static operand can share the only mark of a comparison.
        // Try the paired receipt before describing its first operand alone.
        let mut work = inputs.values().collect::<Vec<_>>();
        work.sort_by_key(|v| v.site.argument == 1 && v.site.address.block != v.site.call.block);
        for input in work {
            let Some(origin) = self.conversion_origin(input) else {
                continue;
            };
            if input.comparison
                && input.site.alternatives.is_empty()
                && matches!(origin, Origin::Borrow { .. })
            {
                continue;
            }
            let Some(pointer) = self.raw_type(input.site.passed.local) else {
                continue;
            };
            let mut candidates = proofs
                .iter()
                .enumerate()
                .filter_map(|(i, p)| {
                    let anchor = self.conversion_anchor(input, &origin, p, inputs)?;
                    let rank = match anchor {
                        Anchor::FinalComparison { .. }
                        | Anchor::Direct
                        | Anchor::Together { .. }
                        | Anchor::Receiver
                        | Anchor::Producer => 0,
                        Anchor::AtAddress => 1,
                        Anchor::BeforeBorrow(_) => 2,
                    };
                    Some((rank, i, anchor))
                })
                .collect::<Vec<_>>();
            // The same borrow can have both a dot and a call icon.
            // The renderer retains the transfer on the arrow. Follow
            // that priority for an identical occurrence.
            candidates.sort_by_key(|(rank, i, _)| {
                (*rank, !matches!(proofs[*i].domain.mark, MarkRef::Arrow(_)))
            });
            for (_, i, mut anchor) in candidates {
                if let Anchor::FinalComparison {
                    earlier, initial, ..
                } = &mut anchor
                {
                    *initial = self.initial_borrow(input, *earlier, md);
                }
                let p = &mut proofs[i];
                let conversion = Box::new(Conversion {
                    site: input.site.clone(),
                    pointer: pointer.clone(),
                    origin: origin.clone(),
                    anchor,
                });
                if matches!(conversion.anchor, Anchor::FinalComparison { .. }) {
                    if attach(
                        p,
                        PointerInput::Conversion {
                            conversion: conversion.clone(),
                        },
                    ) {
                        break;
                    }
                    let mut short = conversion;
                    short.anchor = Anchor::AtAddress;
                    if attach(p, PointerInput::Conversion { conversion: short }) {
                        break;
                    }
                } else {
                    if let Some(cue) = self.index_argument_cue(p, &conversion) {
                        p.cue = Some(cue);
                        if attach(
                            p,
                            PointerInput::Conversion {
                                conversion: conversion.clone(),
                            },
                        ) {
                            break;
                        }
                        p.cue = None;
                    }
                    if attach(p, PointerInput::Conversion { conversion }) {
                        break;
                    }
                }
            }
        }
    }
}
