//! An overloaded projection returns a reference. The recipient may
//! reborrow it or copy its referent. Neither is a transfer of the
//! original reference supplied to the trait method.
use super::*;

mod array;
mod called;
mod element;
mod index;
pub(in super::super) mod index_result;
mod matched;
mod project;
mod projected;
mod receipt;
mod replacement;

impl<'tcx> Compiler<'_, 'tcx> {
    // An ordinary function or explicit method named add (including
    // Add::add) has no + token. Check the actual consumer of a staged
    // input, or the exact normal return edge of the operation.
    pub(super) fn addition(&self, p: &Proven) -> bool {
        let (site, name, end) = match &p.fact {
            Fact::Move { to: Destination::Call { at, callee, .. }, .. }
            | Fact::Copy { to: Destination::Call { at, callee, .. }, .. } => {
                let Some(site) = p.delivery() else { return false };
                if at != &format!("{site:?}") { return false }
                (site, callee, None)
            }
            Fact::Relay {
                receiver, mode: RelayMode::Reborrow { .. } | RelayMode::Lent { .. } | RelayMode::Direct(_), ..
            } => {
                let Some(site) = p.delivery() else { return false };
                (site, receiver, None)
            }
            Fact::Store { stored: Some(s), .. } => {
                let Supply::Produced { at, normal, callee } = &s.source else { return false };
                (*at, callee, Some(*normal))
            }
            Fact::Result {
                callee, via: ResultPath::Whole | ResultPath::WithInputs { .. } | ResultPath::Staged { .. }, ..
            }
            | Fact::Relay { callee, mode: RelayMode::Method { .. }, .. }
            | Fact::End { returning: Some(CallEnd::Named(callee)), .. }
            | Fact::CallerBoundary { boundary: Boundary::Staged { callee, .. }, .. } => {
                let MarkWitness::Edge(site, to) = p.domain.witness else { return false };
                (site, callee, Some(to))
            }
            _ => return false,
        };
        self.addition_call(site, name, end)
    }

    pub(super) fn addition_call(&self, site: Location, name: &str, end: Option<Location>) -> bool {
        matches!(self.term(site), Some(TerminatorKind::Call {
            call_source: CallSource::OverloadedOperator, func, target: Some(target), ..
        }) if end.is_none_or(|to| target.start_location()==to)
            && self.callee(site,func).as_deref()==Some(name)
            && func.const_fn_def().and_then(|(id,_)|self.tcx.trait_of_assoc(id))
                .is_some_and(|tr|self.tcx.is_lang_item(tr,rustc_hir::LangItem::Add)))
    }

    // A two-phase auto-borrow cannot be described as a mutable
    // input to a call until rustc records activation at that call.
    pub(super) fn activated_input(&self, at: Location, temp: Place<'tcx>) -> bool {
        let Some(k) = self.issues.get(&at) else {
            return false;
        };
        let Some((_, bd)) = self.bwf.borrow_set.location_map().get_index(*k) else {
            return false;
        };
        matches!(bd.activation_location(),TwoPhaseActivation::ActivatedAt(call)
            if self.consumer(at,temp)==Some(call) && matches!(self.term(call),Some(TerminatorKind::Call{..})))
    }
    // An explicit &mut can be followed by a two-phase reborrow.
    // Reconstruct both loans before attributing the input to the
    // callee. The end still has to be proved on the normal edge.
    pub(super) fn mutable_input(&self,p:&Proven)->Option<MutableInput>{
        let Fact::Borrow{loan,to:None,usage:None,formatting:None}=p.fact() else{return None};
        if loan.kind!=LoanKind::Mutable || loan.via.is_some() || loan.receiver.is_some() ||
            loan.reborrow_through.is_some() || !loan.source.id.projection.is_empty(){return None}
        let MarkWitness::Point(Cut::At(at))=p.domain.witness else{return None};
        let (slot,Rvalue::Ref(_,BorrowKind::Mut{kind:MutBorrowKind::Default},q))=self.assignment(at)? else{return None};
        if PlaceId::new(self.tcx,*q)!=loan.source.id || loan.issue!=format!("{at:?}") ||
            loan.index!=self.issues.get(&at).copied(){return None}
        let (reserve,_,true)=self.projected_use(*slot,at)? else{return None};
        let (arg,Rvalue::Ref(_,BorrowKind::Mut{kind:MutBorrowKind::TwoPhaseBorrow},base))=self.assignment(reserve)? else{return None};
        if slot.as_local()!=Some(base.local) || base.projection.as_slice()!=[ProjectionElem::Deref] ||
            !self.activated_input(reserve,*arg){return None}
        let activation=self.consumer(reserve,*arg)?;
        let TerminatorKind::Call{func,args,target:Some(next),..}=self.term(activation)? else{return None};
        let after=next.start_location();
        let &[ref only]=&args[..] else{return None};
        if !matches!(only.node,Operand::Move(actual) if actual==*arg) ||
            !self.real_edge(activation,after) || self.mir.source_info(activation).span.from_expansion(){return None}
        let Destination::Call{callee,for_loop:false,explicit_drop:false,..}=self.call_input(activation,func,0)? else{return None};
        if matches!(callee.as_str(),"deref_mut"|"drop"|"next"){return None}
        Some(MutableInput{reserve,activation,after,passed:PlaceId::new(self.tcx,*arg),
            loan:*self.issues.get(&reserve)?,callee})
    }

    pub(super) fn projected_use(
        &self,
        place: Place<'tcx>,
        call: Location,
    ) -> Option<(Location, PlaceId, bool)> {
        let (at, q, reborrow) = self.projected_operand(place, call)?;
        (q.projection[..] == [ProjectionElem::Deref])
            .then(|| (at, PlaceId::new(self.tcx, q), reborrow))
    }

    // Find the first use before interpreting its projection. The
    // ordinary selection proofs need exactly one dereference. A field
    // borrow or an indirect reference needs its own place proof.
    fn projected_operand(
        &self,
        place: Place<'tcx>,
        call: Location,
    ) -> Option<(Location, Place<'tcx>, bool)> {
        let tmp = place.as_local()?;
        if tmp.index() <= self.mir.arg_count
            || self.mir.local_decls[tmp].is_user_variable()
            || self.definitions.get(&tmp)?.as_slice() != [call]
        {
            return None;
        }
        let mut at = call;
        for _ in 0..64 {
            let &[next] = self.next.get(&at)?.as_slice() else {
                return None;
            };
            if self.prev.get(&next)?.as_slice() != [at] || next == call {
                return None;
            }
            at = next;
            let stmt = self.mir[at.block].statements.get(at.statement_index)?;
            match &stmt.kind {
                StatementKind::StorageDead(l) | StatementKind::StorageLive(l) if *l != tmp => {
                    continue
                }
                StatementKind::Nop => continue,
                StatementKind::Assign(a) => {
                    let (q, reborrow) = match a.1 {
                        Rvalue::Ref(
                            _,
                            BorrowKind::Shared
                            | BorrowKind::Mut {
                                kind: MutBorrowKind::Default,
                            },
                            p,
                        ) => (p, true),
                        Rvalue::Ref(
                            _,
                            BorrowKind::Mut {
                                kind: MutBorrowKind::TwoPhaseBorrow,
                            },
                            p,
                        ) if self.activated_input(at, a.0) => (p, true),
                        Rvalue::Use(Operand::Copy(p)) => {
                            let ty = self
                                .tcx
                                .erase_and_anonymize_regions(p.ty(self.mir, self.tcx).ty);
                            if !self
                                .tcx
                                .type_is_copy_modulo_regions(self.mir.typing_env(self.tcx), ty)
                            {
                                return None;
                            }
                            (p, false)
                        }
                        _ => return None,
                    };
                    return (q.local == tmp).then_some((at, q, reborrow));
                }
                _ => return None,
            }
        }
        None
    }

    pub(super) fn operator(&self, issue: Location) -> Option<(Selection, Named, String)> {
        let (tmp, Rvalue::Ref(_, BorrowKind::Shared | BorrowKind::Mut { .. }, src)) =
            self.assignment(issue)?
        else {
            return None;
        };
        let input = self.named(*src)?;
        let call = self.consumer(issue, *tmp)?;
        let TerminatorKind::Call {
            func,
            args,
            destination,
            target: Some(bb),
            ..
        } = self.term(call)?
        else {
            return None;
        };
        let (id, _) = func.const_fn_def()?;
        let tr = self.tcx.trait_of_assoc(id)?;
        let lang = self.tcx.lang_items();
        let operation = if [lang.index_trait(), lang.index_mut_trait()].contains(&Some(tr))
            && args.len() == 2
        {
            ProjectionCall::Index
        } else if [lang.deref_trait(), lang.deref_mut_trait()].contains(&Some(tr))
            && args.len() == 1
        {
            ProjectionCall::Deref
        } else {
            return None;
        };
        if args.first()?.node.place() != Some(*tmp)
            || !destination.ty(self.mir, self.tcx).ty.is_ref()
        {
            return None;
        }
        let (mut store, selected, reborrow) = self.projected_use(*destination, call)?;
        let mut through = vec![];
        let recipient = loop {
            let (dest, _) = self.assignment(store)?;
            if let Some(name) = self.receiving_place(*dest) {
                break name;
            }
            if through.is_empty() && reborrow && operation == ProjectionCall::Index {
                if let Some(name) = self.match_recipient(issue, call, store) {
                    break name;
                }
            }
            if !reborrow || through.len() >= 8 {
                return None;
            }
            let (next, _, true) = self.projected_use(*dest, store)? else {
                return None;
            };
            through.push(store);
            store = next;
        };
        let final_input = match &self.assignment(store)?.1 {
            Rvalue::Ref(_, _, q) | Rvalue::Use(Operand::Copy(q) | Operand::Move(q)) => {
                PlaceId::new(self.tcx, *q)
            }
            _ => return None,
        };
        let use_site = Selection {
            final_input,
            input,
            operation,
            issue,
            call,
            normal: bb.start_location(),
            store,
            selected,
            reborrow,
            through,
        };
        Some((use_site, recipient, self.callee(call, func)?))
    }

    pub(super) fn selection(
        &self,
        at: Location,
        from: &Target,
        to: &Target,
    ) -> Option<(Fact, Vec<Location>, Location, Location)> {
        let Target::Place(column) = from else {
            return None;
        };
        let mut cursor = at;
        let mut hops = 0;
        let issue = loop {
            if hops >= 10 {
                return None;
            }
            let (_, rv) = self.assignment(cursor)?;
            let q = match rv {
                Rvalue::Ref(_, _, q) if self.named(*q).is_some() && cursor == at => break at,
                Rvalue::Ref(_, _, q) | Rvalue::Use(Operand::Copy(q))
                    if q.projection[..] == [ProjectionElem::Deref] =>
                {
                    q
                }
                _ => return None,
            };
            let &[def] = self.definitions.get(&q.local)?.as_slice() else {
                return None;
            };
            if let Some(TerminatorKind::Call { args, .. }) = self.term(def) {
                let tmp = args.first()?.node.place()?.as_local()?;
                let &[issue] = self.definitions.get(&tmp)?.as_slice() else {
                    return None;
                };
                break issue;
            }
            hops += 1;
            cursor = def;
        };
        let (op, dest, callee) = self.operator(issue)?;
        if (at != op.issue && at != op.store)
            || !column.contains(&op.input.id)
            || !self.place_matches(to, self.assignment(op.store)?.0)
        {
            return None;
        }
        let (call, normal, store) = (op.call, op.normal, op.store);
        let mut route = vec![issue, call];
        route.extend_from_slice(&op.through);
        let fact = Fact::Result {
            callee,
            dest,
            via: ResultPath::Selection(op),
        };
        route.push(store);
        Some((fact, route, call, normal))
    }

    // A call-to-binding arrow can carry just the payload selected
    // on one leg. The binding itself must be installed on that leg.
    // A shared result temporary or a row with a similar name is
    // insufficient. Between the call and extraction allow only the
    // discriminant, bookkeeping, switch and disjoint field reads.
    pub(super) fn payload(
        &self,
        at: Location,
        from: &Target,
        to: &Target,
        r: &Request,
    ) -> Option<(Fact, Vec<Location>, (Location, Location), Cue)> {
        let Target::Place(id) = to else { return None };
        if *from != Target::Call(at)
            || !id.projection.is_empty()
            || !matches!(r.domain.mark, MarkRef::Arrow(_))
        {
            return None;
        }
        let TerminatorKind::Call {
            func,
            destination,
            target: Some(bb),
            ..
        } = self.term(at)?
        else {
            return None;
        };
        let start = bb.start_location();
        if r.folded.as_slice() != [Cut::OnEdge(at, start)]
            || !matches!(r.domain.witness,MarkWitness::Edge(x,y) if x==at && y==start)
        {
            return None;
        }
        let tmp = destination.as_local()?;
        if self.mir.local_decls[tmp].is_user_variable()
            || self.definitions.get(&tmp)?.as_slice() != [at]
        {
            return None;
        }
        let &[store] = self.definitions.get(&id.local)?.as_slice() else {
            return None;
        };
        let (dest, Rvalue::Use(op)) = self.assignment(store)? else {
            return None;
        };
        if !self.place_matches(to, *dest) {
            return None;
        }
        let p = op.place()?;
        let [ProjectionElem::Downcast(_, v), ProjectionElem::Field(f, _), ..] = &p.projection[..]
        else {
            return None;
        };
        let mut inner = Vec::new();
        for (base, step) in p.iter_projections().skip(2) {
            let ProjectionElem::Field(i, _) = step else {
                return None;
            };
            inner.push(match base.ty(self.mir, self.tcx).ty.kind() {
                ty::Tuple(_) => i.index().to_string(),
                ty::Adt(adt, _) if adt.is_struct() => {
                    adt.non_enum_variant().fields[i].name.to_string()
                }
                _ => return None,
            });
        }
        if p.local != tmp {
            return None;
        }
        let adt = destination.ty(self.mir, self.tcx).ty.ty_adt_def()?;
        if !adt.is_enum() {
            return None;
        }
        let variant = adt.variant(*v);
        let (split, leg) = self.branch(store)?;
        self.straight(at, split)?;
        self.run(leg, store)?;
        let cue = self.cue(split, leg)?;
        if !matches!(&cue,Cue::Enum{source,choice:Choice::Variant(name),..} if *source==PlaceId::local(tmp) && name==variant.name.as_str())
        {
            return None;
        }
        let mut cursor = start;
        for _ in 0..=self.next.len() {
            if cursor == store {
                break;
            }
            if cursor == split {
                cursor = leg;
                continue;
            }
            if let Some(stmt) = self.mir[cursor.block]
                .statements
                .get(cursor.statement_index)
            {
                match &stmt.kind {
                    StatementKind::Assign(a)
                        if a.0.as_local().is_some_and(|l| l != tmp)
                            && matches!(a.1,Rvalue::Discriminant(q) if q==*destination) => {}
                    StatementKind::Assign(a) if a.0.as_local().is_some_and(|l| l != tmp) => {
                        let Rvalue::Use(ref prior) = a.1 else {
                            return None;
                        };
                        let prior = prior.place()?;
                        if prior.local != tmp || self.run(leg, cursor).is_none() {
                            return None;
                        }
                        // Require the first difference to be a field
                        // number in the very same tuple or struct.
                        // Ordinals determine the place. Region variables
                        // in the types can differ at the two reads.
                        use crate::facts::EndProjection::Field;
                        let x = PlaceId::new(self.tcx, prior);
                        let y = PlaceId::new(self.tcx, p);
                        let distinct = x.projection.iter().zip(&y.projection).find(|(a, b)| a != b);
                        if !matches!(distinct,Some((Field(i),Field(j))) if i!=j) {
                            return None;
                        }
                    }
                    StatementKind::StorageLive(l) | StatementKind::StorageDead(l) if *l != tmp => {}
                    StatementKind::PlaceMention(_)
                    | StatementKind::FakeRead(_)
                    | StatementKind::Nop => {}
                    _ => return None,
                }
                cursor = cursor.successor_within_block()
            } else {
                cursor = match self.term(cursor)? {
                    TerminatorKind::FalseEdge { real_target, .. } => real_target.start_location(),
                    TerminatorKind::Goto { target } => target.start_location(),
                    _ => return None,
                };
            }
        }
        if cursor != store {
            return None;
        }
        let copy = self.tcx.type_is_copy_modulo_regions(
            self.mir.typing_env(self.tcx),
            self.tcx
                .erase_and_anonymize_regions(p.ty(self.mir, self.tcx).ty),
        );
        if !matches!(
            (op, copy),
            (Operand::Move(_), false) | (Operand::Copy(_), true)
        ) {
            return None;
        }
        let via = ResultPath::Payload {
            source: PlaceId::new(self.tcx, p),
            field: variant.fields[*f].name.to_string(),
            variant: variant.name.to_string(),
            arity: variant.fields.len(),
            inner,
            copy,
            split,
            leg,
        };
        let fact = Fact::Result {
            callee: self.callee(at, func)?,
            dest: self.named(*dest)?,
            via,
        };
        Some((fact, vec![at, split, leg, store], (split, leg), cue))
    }

    // Identify the initialization which used this indexing borrow.
    // Do not substitute its destination for the original receiver.
    pub(super) fn index_purpose(&self, issue: Location, end: Location) -> Option<IndexPurpose> {
        let (selection, recipient, _) = self.operator(issue)?;
        if !selection.reborrow
            || selection.operation != ProjectionCall::Index
            || recipient.id.local == RETURN_PLACE
            || !recipient.id.projection.is_empty()
            || self.receiving_place(self.assignment(selection.store)?.0).is_none()
            || self.definitions.get(&recipient.id.local)?.as_slice() != [selection.store]
        {
            return None;
        }
        self.straight(selection.store, end)?;
        Some(IndexPurpose {
            selection,
            recipient,
        })
    }
}

// A producing call and a later consumer can be folded onto a
// single argument mark. Tie that mark to the initial borrow and
// the exact producer operand. Follow only one reference result,
// reborrowed directly into the first use of a fresh scratch.
impl<'tcx> Compiler<'_, 'tcx> {
    pub(super) fn relay(
        &self,
        at: Location,
        from: &Target,
        to: &Target,
        slot: Option<usize>,
        r: &Request,
    ) -> Option<(Fact, Vec<Location>, Location)> {
        let Target::Place(column) = from else {
            return None;
        };
        if *to != Target::Call(at) || slot != Some(0) || !matches!(r.domain.mark, MarkRef::Arrow(_))
        {
            return None;
        }
        let TerminatorKind::Call {
            func,
            args,
            destination,
            target: Some(bb),
            ..
        } = self.term(at)?
        else {
            return None;
        };
        let temp = args.first()?.node.place()?;
        let &[init] = self.definitions.get(&temp.as_local()?)?.as_slice() else {
            return None;
        };
        if self.consumer(init, temp) != Some(at) {
            return None;
        }
        let (q, rv) = self.assignment(init)?;
        if *q != temp {
            return None;
        }
        let mut route = vec![];
        let input = match rv {
            Rvalue::Ref(
                _,
                BorrowKind::Shared
                | BorrowKind::Mut {
                    kind: MutBorrowKind::Default,
                },
                input,
            ) => *input,
            Rvalue::Ref(
                _,
                BorrowKind::Mut {
                    kind: MutBorrowKind::TwoPhaseBorrow,
                },
                input,
            ) if self.activated_input(init, *q) => *input,
            Rvalue::Use(op) => op.place()?,
            _ => return None,
        };
        let source = if let Some(x) = self.named(input) {
            x
        } else {
            if input.projection[..] != [ProjectionElem::Deref] || !matches!(rv, Rvalue::Ref(..)) {
                return None;
            }
            let &[start] = self.definitions.get(&input.local)?.as_slice() else {
                return None;
            };
            let (first, Rvalue::Ref(_, BorrowKind::Shared, x)) = self.assignment(start)? else {
                return None;
            };
            if first.as_local() != Some(input.local) || self.projected_use(*first, start)?.0 != init
            {
                return None;
            }
            route.push(start);
            self.named(*x)?
        };
        route.extend([init, at]);
        if !column.contains(&source.id) || !r.folded.contains(&Cut::At(route[0])) {
            return None;
        }
        let method = self
            .tcx
            .opt_associated_item(func.const_fn_def()?.0)
            .is_some_and(|item| item.is_method());
        if !method && (args.len() != 1 || !matches!(rv, Rvalue::Ref(..))) {
            return None;
        }
        if self.invocation(at, func)
            || self.mir[at.block]
                .terminator()
                .source_info
                .span
                .from_expansion()
        {
            return None;
        }
        // At most one method result. Each scratch reference must
        // be the direct reborrow of the previous one. A non-reference
        // result may instead be the next call's actual value operand.
        let mut passed = *destination;
        let mut read = at;
        let mut reference = None;
        if let Some((issue, arg, _, _)) = self.inner_receiver(at) {
            read = issue;
            passed = arg;
            reference = Some(LoanKind::Shared);
            route.push(issue);
        }
        while passed.ty(self.mir, self.tcx).ty.is_ref() {
            if route.len() > 10 {
                return None;
            }
            let Some((borrow, _, true)) = self.projected_use(passed, read) else {
                break;
            };
            let (next, Rvalue::Ref(_, kind, _)) = self.assignment(borrow)? else {
                return None;
            };
            reference = Some(match kind {
                BorrowKind::Shared => LoanKind::Shared,
                BorrowKind::Mut { .. } => LoanKind::Mutable,
                _ => return None,
            });
            route.push(borrow);
            read = borrow;
            passed = *next;
        }
        let call = self.consumer(read, passed)?;
        let TerminatorKind::Call {
            func: recipient,
            args: received,
            ..
        } = self.term(call)?
        else {
            return None;
        };
        let i = received
            .iter()
            .position(|a| a.node.place() == Some(passed))?;
        if self.invocation(call, recipient)
            || self.mir[call.block]
                .terminator()
                .source_info
                .span
                .from_expansion()
        {
            return None;
        }
        let receiver = self.callee(call, recipient)?;
        let mode = if let Some(kind) = reference {
            let target = self.deref_target(func, *destination);
            RelayMode::Reborrow {
                source,
                kind,
                target,
            }
        } else {
            if !method || !self.raw.mir.steps[&loc(at)].method {
                return None;
            }
            RelayMode::Method {
                source,
                how: self.passing(&received[i].node)?,
            }
        };
        route.push(call);
        let fact = Fact::Relay {
            mode,
            callee: self.callee(at, func)?,
            receiver,
            argument: i + 1,
            passed: PlaceId::new(self.tcx, passed),
        };
        Some((fact, route, bb.start_location()))
    }
}

impl<'tcx> Compiler<'_, 'tcx> {
    // A guard's temporary can share a dot with a named borrow. Require
    // the actual column borrow as well as the specific guard and drop.
    // A Deref result can point anywhere, so make no aliasing claim.
    pub(super) fn guard_drop(
        &self,
        r: &Request,
        column: &PlaceId,
        guard: &PlaceId,
        at: Location,
    ) -> Option<GuardProof> {
        let (issue, _, proof) = self.guard_route(guard, at)?;
        (column.contains(&proof.input.id) && r.folded.contains(&Cut::At(issue))).then_some(proof)
    }

    pub(super) fn guard_route(
        &self,
        guard: &PlaceId,
        at: Location,
    ) -> Option<(Location, Location, GuardProof)> {
        let &[call] = self.definitions.get(&guard.local)?.as_slice() else {
            return None;
        };
        let TerminatorKind::Call {
            func,
            args,
            destination,
            target: Some(_),
            ..
        } = self.term(call)?
        else {
            return None;
        };
        let [arg] = &args[..] else { return None };
        if destination.as_local() != Some(guard.local) || !guard.projection.is_empty() {
            return None;
        }
        let (callee, _) = func.const_fn_def()?;
        let tcx = self.tcx;
        let diag = |ty: Ty<'tcx>, symbol: &str| {
            ty.ty_adt_def().is_some_and(|a| {
                tcx.is_diagnostic_item(rustc_span::Symbol::intern(symbol), a.did())
            })
        };
        let ty = destination.ty(self.mir, tcx).ty;
        let exclusive = diag(ty, "RefCellRefMut");
        if !exclusive && !diag(ty, "RefCellRef") {
            return None;
        }
        let arg = arg.node.place()?;
        let ty::Ref(_, cell, Mutability::Not) = *arg.ty(self.mir, tcx).ty.kind() else {
            return None;
        };
        if !diag(cell, "RefCell") || tcx.trait_of_assoc(callee).is_some() {
            return None;
        }
        self.run(call, at)?;
        let &[borrow] = self.definitions.get(&arg.as_local()?)?.as_slice() else {
            return None;
        };
        let (tmp, Rvalue::Ref(_, BorrowKind::Shared, src)) = self.assignment(borrow)? else {
            return None;
        };
        if *tmp != arg || self.consumer(borrow, arg) != Some(call) {
            return None;
        }
        let (issue, input, deref) = if let Some(direct) = self.named(*src) {
            (borrow, direct, None)
        } else {
            let &[op] = self.definitions.get(&src.local)?.as_slice() else {
                return None;
            };
            let TerminatorKind::Call {
                func,
                args,
                destination,
                target: Some(_),
                ..
            } = self.term(op)?
            else {
                return None;
            };
            let [receiver] = &args[..] else { return None };
            let (id, _) = func.const_fn_def()?;
            if tcx.trait_of_assoc(id)? != tcx.lang_items().deref_trait()?
                || destination.as_local() != Some(src.local)
                || self.projected_use(*destination, op)? != (borrow, PlaceId::new(tcx, *src), true)
            {
                return None;
            }
            let receiver = receiver.node.place()?;
            let &[issue] = self.definitions.get(&receiver.as_local()?)?.as_slice() else {
                return None;
            };
            let (tmp, Rvalue::Ref(_, BorrowKind::Shared, p)) = self.assignment(issue)? else {
                return None;
            };
            if *tmp != receiver || self.consumer(issue, receiver) != Some(op) {
                return None;
            }
            (issue, self.named(*p)?, Some(format!("{op:?}")))
        };
        Some((
            issue,
            call,
            GuardProof {
                input,
                issue: format!("{issue:?}"),
                deref,
                borrow: format!("{borrow:?}"),
                call: format!("{call:?}"),
                exclusive,
            },
        ))
    }
}

impl<'tcx> Compiler<'_, 'tcx> {
    // Use the resolved trait and the type of the actual reference
    // returned by this call. A method called deref need not implement
    // Deref, and a user-defined smart pointer can have any Target.
    pub(super) fn deref_target(&self, f: &Operand<'tcx>, p: Place<'tcx>) -> Option<String> {
        let id = self.tcx.trait_of_assoc(f.const_fn_def()?.0)?;
        let items = self.tcx.lang_items();
        if ![items.deref_trait(), items.deref_mut_trait()].contains(&Some(id)) {
            return None;
        }
        let ty::Ref(_, target, _) = p.ty(self.mir, self.tcx).ty.kind() else {
            return None;
        };
        match target.kind() {
            ty::Str => Some("str".into()),
            ty::Slice(elem)
                if matches!(
                    elem.kind(),
                    ty::Int(_) | ty::Uint(_) | ty::Char | ty::Bool | ty::Float(_)
                ) =>
            {
                Some(format!("[{elem}]"))
            }
            ty::Adt(adt, _)
                if self
                    .tcx
                    .is_lang_item(adt.did(), rustc_hir::LangItem::String) =>
            {
                Some("String".into())
            }
            _ => None,
        }
    }
}


// A call written as Deref::deref or .deref() must remain visible.
// A compiler adjustment has a different CallSource. Check the result,
// immediate reborrow, final argument slot and the original receiver
// again here, independently of the route built by relay().
impl<'tcx> Compiler<'_, 'tcx>{
    pub(super) fn adjustment(&self,p:&Proven)->Option<Adjustment>{
        use rustc_hir::LangItem;
        if matches!(p.fact, Fact::Borrow { to: None, .. }) { return self.array_adjustment(p) }
        if matches!(p.fact, Fact::Store { .. }) { return self.indexed_str_adjustment(p) }
        let Fact::Relay{mode,passed,argument,..}=&p.fact else{return None};
        let (source,kind)=match mode{
            RelayMode::Reborrow{source,kind,..}=>(Some(source),*kind),
            RelayMode::Lent{kind,deref:true}=>(None,*kind),
            _=>return None
        };
        let MarkWitness::Edge(at,ret)=p.domain.witness else{return None};
        let TerminatorKind::Call{call_source:CallSource::OverloadedOperator,func,args,destination,
            target:Some(bb),..}=self.term(at)? else{return None};
        let mutable=kind==LoanKind::Mutable;
        let target=if mutable{LangItem::DerefMut}else{LangItem::Deref};
        if !self.tcx.is_lang_item(self.tcx.trait_of_assoc(func.const_fn_def()?.0)?,target) ||
            args.len()!=1 || bb.start_location()!=ret{return None}
        let input=args[0].node.place()?;
        let ty::Ref(_,base,m)=*input.ty(self.mir,self.tcx).ty.kind() else{return None};
        if m.is_mut()!=mutable{return None}
        let ty::Ref(_,out,_) = *destination.ty(self.mir,self.tcx).ty.kind() else{return None};
        let standard=base.ty_adt_def().is_some_and(|def|
            self.tcx.is_lang_item(def.did(),LangItem::String) && matches!(out.kind(),ty::Str) ||
            self.tcx.is_diagnostic_item(rustc_span::sym::Vec,def.did()) &&
                matches!((base.kind(),out.kind()),(ty::Adt(_,a),ty::Slice(t)) if a.type_at(0)==*t));
        let [before @ ..,call,read,send]=p.route() else{return None};
        if *call!=at || Some(*send)!=p.delivery(){return None}
        let (scratch,Rvalue::Ref(_,k,q))=self.assignment(*read)? else{return None};
        if destination.as_local()!=Some(q.local) || q.projection[..]!=[ProjectionElem::Deref] ||
            !matches!((k,kind),(BorrowKind::Shared,LoanKind::Shared)|(BorrowKind::Mut{..},LoanKind::Mutable))
            || PlaceId::new(self.tcx,*scratch)!=*passed || self.consumer(*read,*scratch)!=Some(*send){return None}
        self.straight(ret,*read)?;
        let TerminatorKind::Call{args,..}=self.term(*send)? else{return None};
        if args.get(argument.checked_sub(1)?)?.node.place()!=Some(*scratch){return None}
        if let Some(source)=source{
            let (&first,more)=before.split_first()?;
            let (a,Rvalue::Ref(_,k,original))=self.assignment(first)? else{return None};
            if self.named(*original).as_ref()!=Some(source) ||
                !matches!((k,kind),(BorrowKind::Shared,LoanKind::Shared)|(BorrowKind::Mut{..},LoanKind::Mutable)){
                return None
            }
            match more{
                [] if *a==input=>(),
                [via]=>{
                    let (b,Rvalue::Ref(_,BorrowKind::Shared,x))=self.assignment(*via)? else{return None};
                    if a.as_local()!=Some(x.local) || x.projection[..]!=[ProjectionElem::Deref] ||
                        *b!=input || kind!=LoanKind::Shared{return None}
                    self.straight(first,*via)?;
                }
                _=>return None
            }
            self.straight(*before.last()?,at)?;
        }else if !before.is_empty(){return None}
        // A Lent proof starts with the returned reference. Walk back
        // to its input only when this exact autoref has one consumer.
        let slice_owner = (|| {
            if !standard {return None}
            let &[def] = self.definitions.get(&input.as_local()?)?.as_slice() else {return None};
            let (dst, Rvalue::Ref(_, _, owner)) = self.assignment(def)? else {return None};
            if *dst != input || self.consumer(def, input) != Some(at) {return None}
            let mut origin = *owner;
            let mut end = def;
            // The conversion may reborrow an explicit &v first.
            // Follow only exact dereferences of single-definition
            // temporary references, never a named reference variable.
            while !self.mir.local_decls[origin.local].is_user_variable() {
                if origin.projection[..] != [ProjectionElem::Deref] || self.names.contains_key(&origin.local) {return None}
                let &[start] = self.definitions.get(&origin.local)?.as_slice() else {return None};
                if start == end || !start.dominates(end,self.mir.basic_blocks.dominators()) {return None}
                self.straight(start,end)?;
                let (place,Rvalue::Ref(_,_,source))=self.assignment(start)? else {return None};
                if place.as_local()!=Some(origin.local) {return None}
                origin=*source;
                end=start;
            }
            if self.shadowed.contains(&origin.local) {return None}
            self.named(origin)
        })();
        Some(Adjustment{input:PlaceId::new(self.tcx,input),result:PlaceId::new(self.tcx,*destination),standard,slice_owner})
    }
}


impl Compiler<'_, '_>{
    pub(super) fn named_immutable_return(&self,p:&Proven)->Option<()>{
        use rustc_hir::{Expr,ExprKind,intravisit::{self,Visitor}};
        let Fact::Borrow{loan,to:Some(Destination::Return),usage:None,..}=&p.fact else{return None};
        let holder=loan.reborrow_through.as_ref()?;
        let MarkWitness::Point(Cut::At(at))=p.domain.witness else{return None};
        let (place,Rvalue::Ref(_,BorrowKind::Shared,x))=self.assignment(at)? else{return None};
        let input=self.mir.local_decls[x.local].ty;
        if place.as_local()!=Some(RETURN_PLACE) || x.projection[..]!=[ProjectionElem::Deref] ||
            holder.id!=PlaceId::local(x.local) || holder.ty!=Category::SharedRef ||
            !self.tcx.type_is_copy_modulo_regions(self.mir.typing_env(self.tcx),
                self.tcx.erase_and_anonymize_regions(input)) ||
            self.tcx.erase_and_anonymize_regions(input)!=self.tcx.erase_and_anonymize_regions(self.mir.return_ty())
            || !self.returns_intact(at){return None}
        struct Path(rustc_span::Span,usize);
        impl<'h> Visitor<'h> for Path{
            fn visit_expr(&mut self,e:&'h Expr<'h>){
                if matches!(e.kind,ExprKind::Path(..)) && e.span.source_equal(self.0){self.1+=1;}
                intravisit::walk_expr(self,e)
            }
        }
        let span=self.mir.source_info(at).span;
        if span.from_expansion() || span.is_dummy(){return None}
        let mut path=Path(span,0);
        path.visit_body(self.tcx.hir_maybe_body_owned_by(self.mir.source.def_id().as_local()?)?);
        let name=self.tcx.sess.source_map().span_to_snippet(span).ok()?;
        (path.1==1 && name.strip_prefix("r#").unwrap_or(&name)==holder.name).then_some(())
    }

    // Only standard indexing lets us say the returned reference
    // points into this collection. Index for a user type can return
    // an unrelated static reference.
    pub(super) fn indexed_owner(&self,p:&Proven)->Option<String>{
        let Fact::Result{via:ResultPath::Selection(s),dest,..}=&p.fact else{return None};
        if s.operation!=ProjectionCall::Index || !s.reborrow ||
            !matches!(dest.ty,Category::SharedRef|Category::MutRef){return None}
        let (_,Rvalue::Ref(_,_,src))=self.assignment(s.issue)? else{return None};
        let ty=src.ty(self.mir,self.tcx).ty;
        if !matches!(ty.kind(),ty::Str|ty::Array(..)|ty::Slice(..)) &&
            !ty.ty_adt_def().is_some_and(|d|self.tcx.is_diagnostic_item(rustc_span::sym::Vec,d.did()) ||
                self.tcx.is_lang_item(d.did(),rustc_hir::LangItem::String)){return None}
        let TerminatorKind::Call{func,args,..}=self.term(s.call)? else{return None};
        let (_,types)=func.const_fn_def()?;
        if types.type_at(0)!=ty || args.len()!=2{return None}
        // SliceIndex is sealed, but user-defined Index<MyKey> for
        // a foreign collection can still select an unrelated value.
        let key=args[1].node.ty(self.mir,self.tcx);
        if !matches!(key.kind(),ty::Uint(ty::UintTy::Usize)) && !key.ty_adt_def()
            .is_some_and(|d|Some(d.did().krate)==self.tcx.lang_items().sized_trait().map(|i|i.krate)){return None}
        if src.projection[..]==[ProjectionElem::Deref] &&
            self.mir.local_decls[src.local].ty.is_ref(){
            return Some(self.named(Place::from(src.local))?.name)
        }
        Some(self.named(*src)?.name)
    }
}

// Keep the trait call and both operands in the proof. Choose a source
// spelling only for implicit operators. Explicit .index() and .deref()
// calls, including methods with coincidentally identical names, stay calls.
#[derive(Serialize)]
pub(in super::super) enum Written {
    Index(String),
    Dereference(String),
    Method { method: String, receiver: String },
    Coercion,
    ImplicitDeref,
}

impl Compiler<'_, '_> {
    pub(super) fn written_operation(&self, p: &Proven) -> Option<Written> {
        if let Fact::Borrow { loan, to: None, .. } = p.fact() {
            let adjustment = p.execution.adjustment.as_ref()?;
            let MarkWitness::Point(Cut::At(at)) = p.domain.witness else { return None };
            let call = self.slice_call(at)?;
            if adjustment.slice_owner.as_ref() != Some(&loan.source) { return None }
            return Some(Written::Method {
                method: self.tcx.item_name(call.method).to_string(),
                receiver: loan.source.name.clone(),
            });
        }
        if let Fact::Result{via:ResultPath::Scratch,dest,..}=&p.fact {
            let MarkWitness::Edge(at,_) = p.domain.witness else {return None};
            let TerminatorKind::Call{destination,..}=self.term(at)? else{return None};
            if PlaceId::new(self.tcx,*destination)!=dest.id || !destination.ty(self.mir,self.tcx).ty.is_ref(){return None}
            let expression=self.operator_expression(at)?;
            return Some(if expression.ends_with(']'){ Written::Index(expression) }else{ Written::Dereference(expression) })
        }
        if let Fact::End{operand:Some(EndOperand::Reborrow(input)),..}=&p.fact {
            let at=*input.route.last()?;
            return self.implicit_deref(at)
        }
        if let Fact::Copy{to:Destination::Call{at,argument:2,..},..}=&p.fact{
            let site=*p.route().last()?;
            if *at!=format!("{site:?}") {return None}
            return self.operator_expression(site).filter(|s|s.ends_with(']')).map(Written::Index)
        }
        let at = match &p.fact {
            Fact::Borrow { to: Some(Destination::Call { at, argument: 1, .. }), .. } => {
                let site = *p.route().last()?;
                if *at != format!("{site:?}") {return None}
                site
            }
            Fact::Relay { .. } => {
                let MarkWitness::Edge(site, _) = p.domain.witness else { return None };
                if let [_, first, via, second] = p.route() {
                    if let Some((issue, _, consumer, label)) = self.inner_receiver(*first) {
                        if site == *first && issue == *via && consumer == *second {
                            return Some(Written::Dereference(label));
                        }
                    }
                }
                site
            }
            _ => return None
        };
        if let Fact::Borrow { usage: Some(BorrowUse::Index(v)), .. } = &p.fact {
            if v.selection.call != at { return None }
            return self.indexed_expression(&v.selection).map(Written::Index)
        }
        self.operator_syntax(at).or_else(|| {
            if matches!(p.fact,Fact::Borrow{..}) {self.implicit_deref(at)} else {None}
        })
    }

    fn implicit_deref(&self,at:Location)->Option<Written>{
        let TerminatorKind::Call{call_source:CallSource::OverloadedOperator,func,..}=self.term(at)? else{return None};
        let tr=self.tcx.trait_of_assoc(func.const_fn_def()?.0)?;
        let lang=self.tcx.lang_items();
        [lang.deref_trait(),lang.deref_mut_trait()].contains(&Some(tr)).then_some(Written::ImplicitDeref)
    }

    fn operator_syntax(&self,at:Location)->Option<Written>{
        let TerminatorKind::Call {
            call_source: CallSource::OverloadedOperator, func, destination, target: Some(next), ..
        } = self.term(at)? else { return None };
        let tr = self.tcx.trait_of_assoc(func.const_fn_def()?.0)?;
        let lang = self.tcx.lang_items();
        let span = self.mir.source_info(at).span;
        if span.from_expansion() || span.is_dummy() { return None }
        if [lang.index_trait(),lang.index_mut_trait()].contains(&Some(tr)) {
            return self.operator_expression(at).map(Written::Index)
        }
        if ![lang.deref_trait(), lang.deref_mut_trait()].contains(&Some(tr)) { return None }
        let text = self.tcx.sess.source_map().span_to_snippet(span).ok()?;
        if text.starts_with('*') {
            return self.operator_expression(at).map(Written::Dereference);
        }
        // The compiler can schedule an unrelated argument between
        // the coercion and its recipient. The explicit borrow and the
        // overloaded operator's destination still identify this step.
        if text.starts_with('&') && !text.contains('(')
            && matches!(destination.ty(self.mir,self.tcx).ty.kind(),ty::Ref(_,target,_)
                if matches!(target.kind(),ty::Slice(_)|ty::Str))
        {
            return Some(Written::Coercion)
        }
        // Confirm that this exact deref output supplies the written
        // method receiver, without an intervening definition or a join.
        let send=self.mir.terminator_loc(*next);
        let TerminatorKind::Call{func,args,..}=self.term(send)? else{return None};
        let method=self.tcx.item_name(func.const_fn_def()?.0).to_string();
        let (read,_,true)=self.projected_use(*destination,at)? else{return None};
        let (given,_)=self.assignment(read)?;
        if !args.iter().any(|a|a.node.place()==Some(*given)) || self.consumer(read,*given)!=Some(send){return None}
        if !self.mir.source_info(send).span.source_equal(span) {
            if text.starts_with('&') && !text.contains('(') {return Some(Written::Coercion)}
            return None
        }
        if args.first()?.node.place()!=Some(*given) {return None}
        let (receiver,_)=text.rsplit_once(&format!(".{method}("))?;
        let receiver = receiver.trim_end();
        if !text.ends_with(')') || receiver.is_empty() || receiver.len()>40 ||
           !receiver.chars().all(|c|c.is_alphanumeric() || "_().".contains(c)){return None}
        Some(Written::Method{method,receiver:receiver.to_owned()})
    }
}

// For the index operand the callee's span covers just the brackets.
// Recover the complete expression with that bracket span, not a guess
// from the column or the first identifier on the row.
impl Compiler<'_, '_> {
    pub(super) fn operator_expression(&self, at: Location) -> Option<String> {
        use rustc_hir::{Expr, ExprKind, UnOp, intravisit::{self, Visitor}};
        let TerminatorKind::Call{call_source:CallSource::OverloadedOperator,func,..}=self.term(at)? else{return None};
        let op=self.tcx.trait_of_assoc(func.const_fn_def()?.0)?;
        let items=self.tcx.lang_items();
        let index=[items.index_trait(),items.index_mut_trait()].contains(&Some(op));
        if !index && ![items.deref_trait(),items.deref_mut_trait()].contains(&Some(op)){return None}
        let span=self.mir.source_info(at).span;
        if span.is_dummy() || span.from_expansion(){return None}
        struct Site<'h>(rustc_span::Span, bool, Vec<&'h Expr<'h>>);
        impl<'h> Visitor<'h> for Site<'h>{
            fn visit_expr(&mut self,e:&'h Expr<'h>){
                let matches=match e.kind{
                    ExprKind::Index(_,_,brackets) if self.1=>brackets.source_equal(self.0),
                    ExprKind::Unary(UnOp::Deref,_) if !self.1=>e.span.source_equal(self.0),
                    _=>false
                };
                if matches && !e.span.from_expansion(){self.2.push(e)}
                intravisit::walk_expr(self,e)
            }
        }
        let mut site=Site(span,index,vec![]);
        site.visit_body(self.tcx.hir_maybe_body_owned_by(self.mir.source.def_id().as_local()?)?);
        let [whole]=site.2.as_slice() else{return None};
        self.operator_label(at, index, whole)
    }

    // The Index call returns a reference. Say "copy" only for the
    // verified direct Copy of its referent into the named binding.
    pub(super) fn index_copy(&self, p: &Proven) -> Option<Location> {
        let Fact::Borrow { loan, usage: Some(BorrowUse::Index(v)), .. } = p.fact() else {
            return None;
        };
        let s = &v.selection;
        if loan.kind != LoanKind::Shared || s.operation != ProjectionCall::Index
            || s.reborrow || !s.through.is_empty() || s.input != loan.source
            || s.selected != s.final_input
        {
            return None;
        }
        let (dest, Rvalue::Use(Operand::Copy(q))) = self.assignment(s.store)? else { return None };
        (matches!(q.projection[..], [ProjectionElem::Deref])
            && PlaceId::new(self.tcx, *q) == s.final_input
            && self.receiving_place(*dest)?.id == v.recipient.id).then_some(s.store)
    }

    pub(super) fn operator_place(&self,p:&Proven)->Option<String>{
        if let Fact::Borrow { usage: Some(BorrowUse::Index(v)), .. } = &p.fact {
            // Ordinary bindings keep the existing purpose sentence.
            let (dst, read) = self.assignment(v.selection.store)?;
            if self.receiving_place(*dst).is_none() {
                let Rvalue::Ref(_, _, q) = read else { return None };
                let expr = self.indexed_expression(&v.selection)?;
                return Some(self.name_projection(*q, 1, expr)?.name);
            }
        }
        if let Some(target) = self.indexed_receipt(p) { return Some(target) }
        let (caller,part)=match &p.fact{
            Fact::Result{via:ResultPath::Portion{source,call,..},..}=>(*call,&source.id),
            Fact::Handoff{delivery}=>match &delivery.origin{ItemOrigin::Projection{part,producer,..}=>(*producer,&part.id),_=>return None},
            _=>return None
        };
        let TerminatorKind::Call{destination,..}=self.term(caller)? else{return None};
        use crate::facts::EndProjection as P;
        if destination.as_local()!=Some(part.local) {return None}
        let expr=self.operator_expression(caller)?;
        let ty::Ref(_,target,_) = *destination.ty(self.mir,self.tcx).ty.kind() else {return None};
        // Place syntax already accounts for the first dereference.
        // Retain each additional projection, with its MIR direction.
        let [P::Deref,rest @ ..] = part.projection.as_slice() else {return None};
        if rest.iter().all(|s|matches!(s,P::Deref)) {
            return Some(format!("{}{expr}","*".repeat(rest.len())))
        }
        // A second postfix operation binds tighter than a leading *.
        let base=if expr.starts_with('*'){format!("({expr})")}else{expr};
        match rest {
            [P::ConstantIndex{offset,from_end:false,..}] if target.is_slice() =>
                Some(format!("{base}[{offset}]")),
            [P::Subslice{from,to:0,from_end:true}] if target.is_slice() =>
                Some(format!("{base}[{from}..]")),
            [P::Field(i)] => {
                let name=match target.kind(){
                    ty::Tuple(fields) if *i<fields.len()=>i.to_string(),
                    ty::Adt(adt,_) if adt.is_struct()=>
                        adt.non_enum_variant().fields.iter().nth(*i)?.name.to_string(),
                    _=>return None
                };
                Some(format!("{base}.{name}"))
            }
            _=>None
        }
    }
}
