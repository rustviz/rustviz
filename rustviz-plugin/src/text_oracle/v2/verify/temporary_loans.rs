//! Precise limits on a temporary borrow or pattern reborrow. A
//! destructor can follow the end of the borrow of the value itself.
use super::*;
use crate::row_space::RowOf;
use rustc_borrowck::consumers::{calculate_borrows_out_of_scope_at_location, BorrowIndex};
mod aggregate;
mod argument;
mod payload;

#[derive(Debug, Serialize)]
pub(in super::super) enum ReceiverOn {
    // The temporary's own result arrow.
    Receipt,
    // An unsized reference to the same whole temporary array.
    Slice {
        #[serde(serialize_with = "location")]
        coercion: Location,
    },
    // Borrowing a field is not borrowing the whole temporary. Keep
    // the receipt as the owner and the loan's exact projected place.
    Field {
        owner: Named,
    },
    // The result flows into the method but has no result arrow.
    Method(String),
    // A temporary Iterator receiver, distinct from its result or item.
    Iterator {
        maker: String,
        ty: Option<String>,
    },
}

#[derive(Debug, Serialize)]
pub(in super::super) enum Limit {
    Argument {
        #[serde(serialize_with = "location")]
        producer: Location,
        #[serde(serialize_with = "location")]
        reborrow: Location,
        region: u32,
        index: Option<usize>,
        #[serde(serialize_with = "location")]
        call: Location,
        argument: usize,
        callee: String,
        assertion: Option<&'static str>,
    },
    Receiver {
        #[serde(serialize_with = "location")]
        producer: Location,
        receiver: PlaceId,
        method: String,
        on: ReceiverOn,
    },
    Payload {
        root: Named,
        variant: String,
        mac: String,
        #[serde(serialize_with = "location")]
        borrow: Location,
    },
    Guard {
        guard: GuardProof,
        #[serde(serialize_with = "location")]
        deref: Location,
        #[serde(serialize_with = "locations")]
        through: Vec<Location>,
        call: Option<String>,
    },
}

#[derive(Debug, Serialize)]
pub(in super::super) struct Interval {
    #[serde(serialize_with = "location")]
    pub issue: Location,
    pub loan: Loan,
    #[serde(serialize_with = "location")]
    pub from: Location,
    #[serde(serialize_with = "location")]
    pub to: Location,
    pub limit: Limit,
}

impl<'tcx> Compiler<'_, 'tcx> {
    fn temporary_issue(&self, local: Local) -> Option<(usize, Location)> {
        self.issue_of_result(local, false)
    }

    fn issue_of_result(&self, local: Local, fields: bool) -> Option<(usize, Location)> {
        let mut candidates = self
            .bwf
            .borrow_set
            .location_map()
            .iter()
            .enumerate()
            .filter(|(_, (_, bd))| {
                let source = bd.borrowed_place();
                source.local == local
                    && source
                        .projection
                        .iter()
                        .all(|e| fields && matches!(e, ProjectionElem::Field(..)))
            });
        let (k, (&issue, _)) = candidates.next()?;
        (candidates.next().is_none() && self.raw.issued.contains(&(k as u32, loc(issue))))
            .then_some((k, issue))
    }

    // Check the trait owning the resolved method. Both an inherent
    // next and a by-value Iterator adapter can look like this chain.
    fn iterator_method(&self, id: rustc_hir::def_id::DefId) -> bool {
        self.tcx.trait_of_assoc(id).is_some_and(|owner| {
            self.tcx
                .is_diagnostic_item(rustc_span::Symbol::intern("Iterator"), owner)
        })
    }

    // Prefer the arrow that receives the temporary. Otherwise follow
    // the method operand backwards from a checked adjacent call.
    fn receiver_limit(&self, p: &Proven, receipts: &BTreeSet<Location>) -> Option<Interval> {
        let MarkWitness::Edge(at, normal) = p.domain.witness else {
            return None;
        };
        if let Fact::Result {
            dest,
            via: ResultPath::Temporary,
            callee,
        } = p.fact()
        {
            if let Some((h, name, start)) = self.method_borrow(at, dest.id.local, None) {
                let owner = match &h.limit {
                    Limit::Receiver {
                        on: ReceiverOn::Field { owner },
                        ..
                    } => owner,
                    _ => &h.loan.source,
                };
                if owner == dest && start == normal && name == *callee {
                    return Some(h);
                }
            }
        }
        let (call, after, method) = match p.fact() {
            Fact::Result {
                via:
                    ResultPath::WithInputs {
                        producer,
                        first,
                        second: None,
                        ..
                    },
                ..
            } if first.argument == 1 => {
                let TerminatorKind::Call { func, args, .. } = self.term(at)? else {
                    return None;
                };
                let outer = self.mir.source_info(at).span;
                let inner = self.mir.source_info(first.call).span;
                if !self
                    .tcx
                    .opt_associated_item(func.const_fn_def()?.0)?
                    .is_method()
                    || args.first()?.span != inner
                    || !outer.contains(inner)
                    || self.tcx.row_of(outer) != self.tcx.row_of(outer.shrink_to_hi())
                {
                    return None;
                }
                (first.call, first.normal, producer)
            }
            Fact::Relay {
                mode: RelayMode::Direct(_) | RelayMode::QuestionMark(_),
                argument: 1,
                callee,
                ..
            }
            | Fact::Result {
                via: ResultPath::Temporary | ResultPath::Whole,
                callee,
                ..
            } => (at, normal, callee),
            _ => return None,
        };
        let TerminatorKind::Call { func, args, .. } = self.term(call)? else {
            return None;
        };
        let iterator = self.iterator_method(func.const_fn_def()?.0);
        if !iterator
            && !matches!(
                p.fact(),
                Fact::Result {
                    via: ResultPath::Temporary,
                    ..
                }
            )
        {
            return None;
        }
        let slot = args.first()?.node.place()?;
        let (_, Rvalue::Ref(_, _, q)) = self.assignment(self.prior(slot, call)?)? else {
            return None;
        };
        let local = q.as_local()?;
        let &[producer] = self.definitions.get(&local)?.as_slice() else {
            return None;
        };
        if receipts.contains(&producer) {
            return None;
        }
        // A closure in a later argument can span several rows. A
        // whole result arrow already identifies the exact return
        // edge. It need not be on the iterator producer's row.
        let result = matches!(
            p.fact(),
            Fact::Result {
                via: ResultPath::Whole,
                ..
            }
        )
        .then_some(at);
        let (mut h, name, _) = self.method_borrow(producer, local, result)?;
        let Limit::Receiver {
            method: actual, on, ..
        } = &mut h.limit
        else {
            return None;
        };
        if h.from != call || h.to != after || method != actual {
            return None;
        }
        *on = match (iterator, h.loan.kind, p.fact()) {
            (
                true,
                LoanKind::Mutable,
                Fact::Relay { .. }
                | Fact::Result {
                    via: ResultPath::WithInputs { .. } | ResultPath::Whole,
                    ..
                },
            ) => ReceiverOn::Iterator {
                maker: name,
                ty: self.mir.local_decls[local]
                    .ty
                    .ty_adt_def()
                    .map(|adt| self.tcx.item_name(adt.did()).to_string()),
            },
            (
                _,
                LoanKind::Shared,
                Fact::Result {
                    via: ResultPath::Temporary,
                    ..
                },
            ) => ReceiverOn::Method(name),
            _ => return None,
        };
        Some(h)
    }

    pub(super) fn temporary_member(&self, place: Place<'tcx>, owner: &Named) -> Option<Named> {
        let mut result = self.name_projection(place, 0, owner.name.clone())?;
        // Use the actual ADT field, not the spelling of the
        // expression that rustc adjusted for the receiver.
        if let [ProjectionElem::Field(index, _)] = place.projection[..] {
            if let ty::Adt(def, _) = self.mir.local_decls[place.local].ty.kind() {
                if def.is_struct() {
                    let field = def.non_enum_variant().fields[index].name;
                    if !field.as_str().starts_with(|c: char| c.is_ascii_digit()) {
                        result.name = format!("{}’s {field} field", owner.name);
                    }
                }
            }
        }
        Some(result)
    }

    // A call can return a reference into its receiver, so seeing the
    // argument consumed is insufficient to bound the borrow.
    fn method_borrow(
        &self,
        producer: Location,
        local: Local,
        result: Option<Location>,
    ) -> Option<(Interval, String, Location)> {
        let (dest, name, start) = self.temporary_result(producer, local)?;
        if dest.ty != Category::Value {
            return None;
        }
        let (k, issue) = self.issue_of_result(dest.id.local, true)?;
        let bd = self.bwf.borrow_set.location_map().get(&issue)?;
        let source = bd.borrowed_place();
        let (borrowed, on) = if source.as_local() == Some(dest.id.local) {
            (dest.clone(), ReceiverOn::Receipt)
        } else {
            let field = self.temporary_member(source, &dest)?;
            if field.ty != Category::Value || field.id.projection.is_empty() {
                return None;
            }
            (field, ReceiverOn::Field { owner: dest })
        };
        self.straight(start, issue)?;
        let from = self.consumer(issue, bd.assigned_place())?;
        let receiver = self.activation_method(issue, from)?;
        let TerminatorKind::Call {
            args,
            target: Some(bb),
            call_source: CallSource::Normal,
            ..
        } = self.term(from)?
        else {
            return None;
        };
        let span = self.mir.source_info(producer).span;
        let outer = self.mir.source_info(from).span;
        let projection = self.mir.source_info(issue).span;
        if projection.from_expansion()
            || projection.is_dummy()
            || projection.lo() != span.lo()
            || !projection.contains(span)
            || source.projection.is_empty() != (span == projection)
            || args.first()?.span != projection
            || !outer.contains(projection)
            || outer.lo() != span.lo()
            || (result != Some(from)
                && self.tcx.row_of(span) != self.tcx.row_of(outer.shrink_to_hi()))
        {
            return None;
        }
        let kind = match (bd.kind(), bd.activation_location()) {
            (BorrowKind::Shared, TwoPhaseActivation::NotTwoPhase) => LoanKind::Shared,
            (
                BorrowKind::Mut {
                    kind: MutBorrowKind::TwoPhaseBorrow,
                },
                TwoPhaseActivation::ActivatedAt(at),
            ) if at == from => LoanKind::Mutable,
            _ => return None,
        };
        let loan = Loan {
            source: borrowed,
            region: bd.region().as_u32(),
            kind,
            issue: format!("{issue:?}"),
            index: Some(k),
            receiver: None,
            reborrow_through: None,
            needs_mut: None,
            via: None,
        };
        let to = bb.start_location();
        if !self.ends(issue, &loan, from, to) {
            return None;
        }
        let limit = Limit::Receiver {
            producer,
            receiver: receiver.receiver,
            method: receiver.method,
            on,
        };
        Some((
            Interval {
                issue,
                loan,
                from,
                to,
                limit,
            },
            name,
            start,
        ))
    }

    // Re-read the actual assignment, the receiver operand and DefId.
    // Check that the reservation activates on this exact call and that
    // both named transitions describe the normal successor.
    fn check_receiver_limit(&self, p: &Proven, h: &Interval) -> Option<()> {
        let Limit::Receiver {
            producer,
            receiver,
            method,
            on,
        } = &h.limit
        else {
            return None;
        };
        if let ReceiverOn::Slice { coercion } = on {
            return self.check_slice_limit(p, h, *producer, *coercion, receiver, method);
        }
        let at = *producer;
        let TerminatorKind::Call {
            destination,
            target: Some(next),
            func: maker,
            ..
        } = self.term(at)?
        else {
            return None;
        };
        let (slot, Rvalue::Ref(r, bk, source)) = self.assignment(h.issue)? else {
            return None;
        };
        let ty::ReVar(vid) = r.kind() else {
            return None;
        };
        let b = self.bwf.borrow_set.location_map().get(&h.issue)?;
        let TerminatorKind::Call {
            func,
            args,
            target: Some(bb),
            call_source: CallSource::Normal,
            ..
        } = self.term(h.from)?
        else {
            return None;
        };
        let (id, _) = func.const_fn_def()?;
        let start = next.start_location();
        let span = self.mir.source_info(at).span;
        let projection = self.mir.source_info(h.issue).span;
        let dest = if let ReceiverOn::Field { owner } = on {
            if destination.as_local() != Some(source.local)
                || destination.as_local() != Some(owner.id.local)
                || !owner.id.projection.is_empty()
                || source.projection.is_empty()
                || !source
                    .projection
                    .iter()
                    .all(|p| matches!(p, ProjectionElem::Field(..)))
                || !projection.contains(span)
                || projection.lo() != span.lo()
                || projection == span
                || self.temporary_member(*source, owner)? != h.loan.source
                || h.loan.source.ty != Category::Value
                || self.temporary_result(at, source.local)?.0 != *owner
            {
                return None;
            }
            owner
        } else {
            if destination != source
                || source.as_local() != Some(h.loan.source.id.local)
                || span != projection
            {
                return None;
            }
            &h.loan.source
        };
        if let ReceiverOn::Iterator { ty, .. } = on {
            if !self.iterator_method(id) || h.loan.kind != LoanKind::Mutable {
                return None;
            }
            let source_ty = source.ty(self.mir, self.tcx).ty;
            let actual = match source_ty.kind() {
                ty::Adt(def, _) => Some(self.tcx.item_name(def.did()).to_string()),
                _ => None,
            };
            if actual != *ty {
                return None;
            }
        }
        let callee = match (p.fact(), on) {
            (
                Fact::Result {
                    dest: shown,
                    via: ResultPath::Temporary,
                    callee,
                },
                ReceiverOn::Receipt | ReceiverOn::Field { .. },
            ) if dest == shown && p.domain.witness == MarkWitness::Edge(at, start) => callee,
            (
                Fact::Result {
                    via: ResultPath::Temporary,
                    callee,
                    ..
                },
                ReceiverOn::Method(name),
            ) if method == callee
                && h.loan.kind == LoanKind::Shared
                && p.domain.witness == MarkWitness::Edge(h.from, h.to) =>
            {
                name
            }
            (
                Fact::Result {
                    via:
                        ResultPath::WithInputs {
                            first,
                            second: None,
                            producer,
                            ..
                        },
                    ..
                },
                ReceiverOn::Iterator { maker: name, .. },
            ) if producer == method
                && first.call == h.from
                && first.normal == h.to
                && first.argument == 1 =>
            {
                // The outer method must take this result as its own
                // receiver in the same written expression.
                let MarkWitness::Edge(outer, success) = p.domain.witness else {
                    return None;
                };
                let TerminatorKind::Call { destination, .. } = self.term(h.from)? else {
                    return None;
                };
                let TerminatorKind::Call {
                    args,
                    func,
                    target: Some(target),
                    call_source: CallSource::Normal,
                    ..
                } = self.term(outer)?
                else {
                    return None;
                };
                let inner = self.mir.source_info(h.from).span;
                let text = self.mir.source_info(outer).span;
                if !self
                    .tcx
                    .opt_associated_item(func.const_fn_def()?.0)?
                    .is_method()
                    || success != target.start_location()
                    || args.first()?.node.place() != Some(*destination)
                    || first.temporary != PlaceId::new(self.tcx, *destination)
                    || self.consumer(h.from, *destination) != Some(outer)
                    || args.first()?.span != inner
                    || text.from_expansion()
                    || !text.contains(inner)
                    || self.tcx.row_of(text) != self.tcx.row_of(text.shrink_to_hi())
                {
                    return None;
                }
                name
            }
            (
                Fact::Relay {
                    mode: RelayMode::Direct(_) | RelayMode::QuestionMark(_),
                    callee,
                    argument: 1,
                    passed: result,
                    ..
                }
                | Fact::Result {
                    callee,
                    via: ResultPath::Whole,
                    dest: Named { id: result, .. },
                },
                ReceiverOn::Iterator { maker: name, .. },
            ) if callee == method && p.domain.witness == MarkWitness::Edge(h.from, h.to) => {
                let TerminatorKind::Call { destination, .. } = self.term(h.from)? else {
                    return None;
                };
                if PlaceId::new(self.tcx, *destination) != *result {
                    return None;
                }
                // Only the result flows to Try::branch. The mutable
                // receiver loan is already gone on entry to this step.
                if matches!(
                    p.fact(),
                    Fact::Relay {
                        mode: RelayMode::QuestionMark(_),
                        ..
                    }
                ) {
                    let pass = self.consumer(h.from, *destination)?;
                    let TerminatorKind::Call { func, args, .. } = self.term(pass)? else {
                        return None;
                    };
                    let [arg] = &args[..] else { return None };
                    if !self
                        .tcx
                        .is_lang_item(func.const_fn_def()?.0, rustc_hir::LangItem::TryTraitBranch)
                        || !self
                            .mir
                            .source_info(pass)
                            .span
                            .is_desugaring(rustc_span::DesugaringKind::QuestionMark)
                        || !arg.span.source_equal(self.mir.source_info(h.from).span)
                        || arg.node.place() != Some(*destination)
                        || self.run(h.to, pass).is_none()
                    {
                        return None;
                    }
                }
                name
            }
            _ => return None,
        };
        let outer = self.mir.source_info(h.from).span;
        let active = match h.loan.kind {
            LoanKind::Unique => false,
            LoanKind::Shared => {
                *bk == BorrowKind::Shared
                    && b.activation_location() == TwoPhaseActivation::NotTwoPhase
            }
            LoanKind::Mutable => {
                matches!(
                    bk,
                    BorrowKind::Mut {
                        kind: MutBorrowKind::TwoPhaseBorrow
                    }
                ) && b.activation_location() == TwoPhaseActivation::ActivatedAt(h.from)
            }
        };
        (self.real_edge(at, start)
            && self.callee(at, maker)?.as_str() == callee
            && dest.ty == Category::Value
            && b.borrowed_place() == *source
            && PlaceId::new(self.tcx, *source) == h.loan.source.id
            && self.straight(start, h.issue).is_some()
            && vid.as_u32() == h.loan.region
            && b.assigned_place() == *slot
            && *bk == b.kind()
            && active
            && PlaceId::new(self.tcx, *slot) == *receiver
            && self.consumer(h.issue, *slot) == Some(h.from)
            && self.tcx.opt_associated_item(id)?.is_method()
            && self.tcx.opt_item_name(id)?.as_str() == method
            && !span.from_expansion()
            && !outer.from_expansion()
            && !projection.from_expansion()
            && args.first()?.span == projection
            && outer.contains(projection)
            && outer.lo() == span.lo()
            && (self.tcx.row_of(span) == self.tcx.row_of(outer.shrink_to_hi())
                || matches!(
                    p.fact(),
                    Fact::Result {
                        via: ResultPath::Whole,
                        ..
                    }
                ) && matches!(on, ReceiverOn::Iterator { .. }))
            && matches!(args.first()?.node,Operand::Move(q) if q==*slot)
            && bb.start_location() == h.to)
            .then_some(())
    }

    // A temporary Ref or RefMut can itself be borrowed. Its
    // destruction releases the dynamic borrow at a different point.
    fn guard_limit(&self, p: &Proven) -> Option<Interval> {
        let Fact::Result {
            dest,
            via: ResultPath::Temporary,
            ..
        } = p.fact()
        else {
            return None;
        };
        let MarkWitness::Edge(result, start) = p.domain.witness else {
            return None;
        };
        let items = self.tcx.lang_items();
        let (k, issue) = self.temporary_issue(dest.id.local)?;
        let bd = self.bwf.borrow_set.location_map().get(&issue)?;
        if self.named(bd.borrowed_place()).is_some() {
            return None;
        }
        self.straight(start, issue)?;
        let (_, producer, guard) = self.guard_route(&dest.id, issue)?;
        if producer != result {
            return None;
        }
        let (kind, trait_id) = match bd.kind() {
            BorrowKind::Shared => (LoanKind::Shared, items.deref_trait()?),
            BorrowKind::Mut {
                kind: MutBorrowKind::Default,
            } if guard.exclusive => (LoanKind::Mutable, items.deref_mut_trait()?),
            _ => return None,
        };
        let loan = Loan {
            source: dest.clone(),
            region: bd.region().as_u32(),
            kind,
            issue: format!("{issue:?}"),
            index: Some(k),
            receiver: None,
            reborrow_through: None,
            needs_mut: None,
            via: None,
        };
        let deref = self.consumer(issue, bd.assigned_place())?;
        let TerminatorKind::Call {
            func,
            args,
            destination,
            target: Some(bb),
            ..
        } = self.term(deref)?
        else {
            return None;
        };
        if self.tcx.trait_of_assoc(func.const_fn_def()?.0)? != trait_id
            || args.len() != 1
            || args[0].node.place() != Some(bd.assigned_place())
        {
            return None;
        }
        let output = destination.as_local()?;
        let mut at = bb.start_location();
        for _ in 0..self.next.len() {
            let &[to] = self.next.get(&at)?.as_slice() else {
                return None;
            };
            if self.ends(issue, &loan, at, to) {
                let (through, call) = if let Some(TerminatorKind::Call {
                    func,
                    args,
                    target: Some(next),
                    ..
                }) = self.term(at)
                {
                    let arg = args.first()?.node.place()?;
                    let borrow = self.prior(arg, at)?;
                    let (dst, Rvalue::Ref(_, _, place)) = self.assignment(borrow)? else {
                        return None;
                    };
                    if *dst != arg
                        || place.local != output
                        || place.projection.as_slice() != [ProjectionElem::Deref]
                        || self.consumer(borrow, arg) != Some(at)
                        || next.start_location() != to
                    {
                        return None;
                    }
                    (vec![borrow], Some(self.callee(at, func)?))
                } else {
                    let (lhs, _) = self.assignment(at)?;
                    if kind != LoanKind::Mutable
                        || lhs.local != output
                        || lhs.projection.as_slice() != [ProjectionElem::Deref]
                    {
                        return None;
                    }
                    (vec![], None)
                };
                let limit = Limit::Guard {
                    guard,
                    deref,
                    through,
                    call,
                };
                return Some(Interval {
                    issue,
                    loan,
                    from: at,
                    to,
                    limit,
                });
            }
            if self.prev.get(&to)?.as_slice() != [at] {
                return None;
            }
            at = to;
        }
        None
    }
    // Match ergonomics can create a shared reborrow through an
    // unnamed reference. Rustc records its region but need not assign
    // a BorrowIndex. Resolve the source from the actual downcast.
    fn payload_limit(&self, p: &Proven) -> Option<Interval> {
        let Fact::Store {
            dest, origin: None, ..
        } = p.fact()
        else {
            return None;
        };
        let MarkWitness::Point(Cut::At(issue)) = p.domain.witness else {
            return None;
        };
        self.pattern_interval(dest, issue, Some(p))
    }

    // The last-use pass has no selected receipt. Keep its original
    // single-entry condition even if an arm-local receipt exists.
    pub(super) fn payload_borrow(&self, dest: &Named, issue: Location) -> Option<Interval> {
        self.pattern_interval(dest, issue, None)
    }

    fn pattern_interval(
        &self,
        dest: &Named,
        issue: Location,
        receipt: Option<&Proven>,
    ) -> Option<Interval> {
        let (slot, Rvalue::Ref(r, BorrowKind::Shared, q)) = self.assignment(issue)? else {
            return None;
        };
        let [ProjectionElem::Deref, ProjectionElem::Downcast(_, v), ProjectionElem::Field(f, _)] =
            q.projection.as_slice()
        else {
            return None;
        };
        let ty::ReVar(vid) = r.kind() else {
            return None;
        };
        if slot.as_local() != Some(dest.id.local)
            || dest.ty != Category::SharedRef
            || f.index() != 0
            || self.bwf.borrow_set.location_map().contains_key(&issue)
            || self.exposed.contains(&q.local)
            || self.named(Place::from(q.local)).is_some()
        {
            return None;
        }
        let &[borrow] = self.definitions.get(&q.local)?.as_slice() else {
            return None;
        };
        let (dst, Rvalue::Ref(_, BorrowKind::Shared, base)) = self.assignment(borrow)? else {
            return None;
        };
        if dst.as_local() != Some(q.local)
            || !self
                .mir
                .basic_blocks
                .dominators()
                .dominates(borrow.block, issue.block)
            || borrow.block == issue.block && borrow >= issue
        {
            return None;
        }
        let root = self.named(*base)?;
        let adt = base.ty(self.mir, self.tcx).ty.ty_adt_def()?;
        if !adt.is_enum() || adt.variant(*v).fields.len() != 1 {
            return None;
        }
        let variant = adt.variant(*v).name.to_string();
        let contents = if self.string_origin(q.ty(self.mir, self.tcx).ty).is_some() {
            "String"
        } else {
            "value"
        };
        let source = Named {
            id: PlaceId::new(self.tcx, *q),
            ty: Category::Value,
            components: vec![],
            name: format!("the {contents} in {}’s {variant} variant", root.name),
        };
        let loan = Loan {
            source,
            receiver: Some(dest.clone()),
            index: None,
            region: vid.as_u32(),
            issue: format!("{issue:?}"),
            kind: LoanKind::Shared,
            needs_mut: None,
            via: None,
            reborrow_through: None,
        };
        let mut from = issue;
        let mut joined = false;
        let region = self.raw.regions.get(&loan.region)?;
        for _ in 0..self.next.len() {
            let &[to] = self.next.get(&from)?.as_slice() else {
                return None;
            };
            if !region.contains(&loc(from)) || !self.real_edge(from, to) {
                return None;
            }
            if !region.contains(&loc(to)) {
                if !joined && !self.ends(issue, &loan, from, to) {
                    return None;
                }
                let TerminatorKind::Call {
                    target: Some(next), ..
                } = self.term(from)?
                else {
                    return None;
                };
                if next.start_location() != to {
                    return None;
                }
                let id = self
                    .mir
                    .source_info(from)
                    .span
                    .ctxt()
                    .outer_expn()
                    .expn_data()
                    .macro_def_id?;
                let mac = [
                    "print", "println", "eprint", "eprintln", "format", "write", "writeln",
                ]
                .into_iter()
                .find(|m| {
                    self.tcx
                        .is_diagnostic_item(rustc_span::Symbol::intern(&format!("{m}_macro")), id)
                })?
                .to_owned();
                if joined {
                    self.print_after_arm(receipt?, issue, from, &mac)?;
                }
                return Some(Interval {
                    issue,
                    loan,
                    from,
                    to,
                    limit: Limit::Payload {
                        root,
                        variant,
                        mac,
                        borrow,
                    },
                });
            }
            if self.prev.get(&to)?.as_slice() != [from] {
                if joined || receipt.is_none() {
                    return None;
                }
                joined = true;
            }
            from = to
        }
        None
    }
    fn check_payload(&self, p: &Proven, h: &Interval) -> Option<()> {
        let Limit::Payload {
            root,
            variant,
            borrow,
            ..
        } = &h.limit
        else {
            return None;
        };
        let (ptr, Rvalue::Ref(_, BorrowKind::Shared, base)) = self.assignment(*borrow)? else {
            return None;
        };
        let (out, Rvalue::Ref(_, BorrowKind::Shared, src)) = self.assignment(h.issue)? else {
            return None;
        };
        let [ProjectionElem::Deref, ProjectionElem::Downcast(_, v), ProjectionElem::Field(f, ty)] =
            src.projection.as_slice()
        else {
            return None;
        };
        let adt = base.ty(self.mir, self.tcx).ty.ty_adt_def()?;
        if !adt.is_enum()
            || adt.variant(*v).name.as_str() != variant
            || adt.variant(*v).fields.len() != 1
            || f.index() != 0
            || ptr.as_local() != Some(src.local)
            || self.named(*base)? != *root
            || PlaceId::new(self.tcx, *src) != h.loan.source.id
            || &self.named(*out)? != h.loan.receiver.as_ref()?
        {
            return None;
        }
        if self.straight(h.issue, h.from).is_none() {
            self.check_payload_path(p, h)?;
        }
        let contents = if ty.ty_adt_def().is_some_and(|adt| {
            self.tcx
                .is_lang_item(adt.did(), rustc_hir::LangItem::String)
        }) {
            "String"
        } else {
            "value"
        };
        (h.loan.source.name == format!("the {contents} in {}’s {variant} variant", root.name))
            .then_some(())
    }

    // The verifier supplies the polling label later. Preview it here
    // because the template can choose shorter words under a long label.
    // If either reading still exceeds the limit, keep the old receipt.
    fn attach_interval(&self, proof: &mut Proven, interval: Interval) {
        proof.execution.interval = Some(interval);
        let polling = matches!(
            self.mir
                .source
                .def_id()
                .as_local()
                .and_then(|id| self.tcx.coroutine_kind(id)),
            Some(rustc_hir::CoroutineKind::Desugared(
                rustc_hir::CoroutineDesugaring::Async,
                _
            ))
        );
        let previous = polling.then(|| {
            let frame = self.async_frame().unwrap_or_else(|| "this future".into());
            proof.execution.poll.replace(frame)
        });
        let (long, brief) = templates::render(proof);
        if let Some(saved) = previous {
            proof.execution.poll = saved;
        }
        if long.split_whitespace().count() > 25 || brief.split_whitespace().count() > 25 {
            proof.execution.interval = None;
        }
    }
}

impl state::State<'_, '_> {
    pub(super) fn temporary_intervals(
        &mut self,
        c: &Compiler<'_, '_>,
        out: &mut [Proven],
        gaps: &mut Vec<Value>,
    ) {
        let exits = std::cell::OnceCell::new();
        let receipts = out
            .iter()
            .filter_map(|p| match (&p.fact, &p.domain.witness) {
                (
                    Fact::Result {
                        via: ResultPath::Temporary,
                        ..
                    },
                    MarkWitness::Edge(at, _),
                ) => Some(*at),
                _ => None,
            })
            .collect();
        // A creation dot can also describe the inputs that built it.
        // Its borrow must not precede those member receipts.
        let with_members: BTreeSet<_> = out
            .iter()
            .filter_map(|p| match p.fact() {
                Fact::Store {
                    origin: Some(StoreOrigin::Element { .. } | StoreOrigin::Member { .. }),
                    ..
                } => Some(p.node),
                _ => None,
            })
            .collect();
        for proof in out {
            if proof.execution.phrase.is_some()
                || (matches!(
                    proof.fact(),
                    Fact::Store {
                        origin: Some(StoreOrigin::Aggregate { .. }),
                        ..
                    }
                ) && with_members.contains(&proof.node))
            {
                continue;
            }
            let Some(interval) = c
                .guard_limit(proof)
                .or_else(|| c.payload_limit(proof))
                .or_else(|| c.argument_limit(proof))
                .or_else(|| c.slice_limit(proof))
                .or_else(|| c.receiver_limit(proof, &receipts))
            else {
                continue;
            };
            let Interval {
                issue,
                ref loan,
                from,
                to,
                ..
            } = interval;
            let Some(k) = loan.index else {
                let valid = c.check_payload(proof, &interval).is_some()
                    && c.uses
                        .refs
                        .get(&loan.issue)
                        .is_some_and(|(at, vid, src, kind)| {
                            *at == issue
                                && *vid == loan.region
                                && *src == loan.source.id
                                && *kind == LoanKind::Shared
                        })
                    && c.raw.regions.get(&loan.region).is_some_and(|points| {
                        points.contains(&loc(from)) && !points.contains(&loc(to))
                    })
                    && c.real_edge(from, to)
                    && !c.bwf.borrow_set.location_map().contains_key(&issue);
                if valid {
                    c.attach_interval(proof, interval);
                } else {
                    gaps.push(json!({"reason":"payload region mismatch","node":proof.node,"interval":interval}))
                }
                continue;
            };
            // Independent of the classifier's backwards region search.
            // Require membership in rustc's actual Borrows set before
            // the cut and its computed out-of-scope list on that edge.
            let retired = exits.get_or_init(|| {
                calculate_borrows_out_of_scope_at_location(
                    c.mir,
                    &c.bwf.region_inference_context,
                    &c.bwf.borrow_set,
                )
            });
            let valid = c
                .bwf
                .borrow_set
                .location_map()
                .get(&issue)
                .is_some_and(|b| {
                    b.region().as_u32() == loan.region
                        && (matches!(
                            (b.kind(), loan.kind),
                            (BorrowKind::Shared, LoanKind::Shared)
                                | (
                                    BorrowKind::Mut {
                                        kind: MutBorrowKind::Default
                                    },
                                    LoanKind::Mutable
                                )
                        ) || (matches!(interval.limit, Limit::Receiver { .. })
                            && matches!(
                                (b.kind(), loan.kind),
                                (
                                    BorrowKind::Mut {
                                        kind: MutBorrowKind::TwoPhaseBorrow
                                    },
                                    LoanKind::Mutable
                                )
                            )))
                        && loan.issue == format!("{issue:?}")
                        && PlaceId::new(c.tcx, b.borrowed_place()) == loan.source.id
                })
                && c.bwf.borrow_set.location_map().get_index_of(&issue) == Some(k)
                && c.real_edge(from, to)
                && self.in_scope(k, from, false)
                && !self.in_scope(k, to, false)
                && retired
                    .get(&to)
                    .is_some_and(|v| v.contains(&BorrowIndex::from_usize(k)))
                && match &interval.limit {
                    Limit::Payload { .. } => false,
                    Limit::Receiver { .. } => c.check_receiver_limit(proof, &interval).is_some(),
                    Limit::Argument { index, .. } => {
                        c.check_argument_limit(proof, &interval).is_some()
                            && index.is_none_or(|n| {
                                self.in_scope(n, from, false)
                                    && !self.in_scope(n, to, false)
                                    && retired
                                        .get(&to)
                                        .is_some_and(|v| v.contains(&BorrowIndex::from_usize(n)))
                            })
                    }
                    Limit::Guard {
                        deref,
                        through,
                        call,
                        guard,
                    } => {
                        let source = c.mir.local_decls[loan.source.id.local].ty;
                        let shape = if guard.exclusive {
                            "RefCellRefMut"
                        } else {
                            "RefCellRef"
                        };
                        source.ty_adt_def().is_some_and(|d| {
                            c.tcx
                                .is_diagnostic_item(rustc_span::Symbol::intern(shape), d.did())
                        }) && matches!(c.term(*deref),Some(TerminatorKind::Call{destination,..}) if
                        match (through.as_slice(),call){
                            ([],None)=>loan.kind==LoanKind::Mutable && matches!(c.assignment(from),
                                Some((lhs,_)) if destination.as_local()==Some(lhs.local) && lhs.projection.as_slice()==[ProjectionElem::Deref]),
                            ([read],Some(name))=>matches!(c.assignment(*read),Some((receiver,Rvalue::Ref(_,_,q))) if
                                destination.as_local()==Some(q.local) && q.projection.as_slice()==[ProjectionElem::Deref] &&
                                matches!(c.term(from),Some(TerminatorKind::Call{func,args,target:Some(bb),..})
                                    if args.first().and_then(|arg|arg.node.place())==Some(*receiver) && bb.start_location()==to &&
                                        c.callee(from,func).as_ref()==Some(name))),
                            _=>false
                        })
                    }
                };
            if !valid {
                gaps.push(json!({"reason":"temporary interval mismatch","node":proof.node,"interval":interval}));
                continue;
            }
            c.attach_interval(proof, interval);
        }
    }
}
