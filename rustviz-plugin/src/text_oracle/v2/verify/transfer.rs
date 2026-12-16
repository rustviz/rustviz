//! Transfers, including staging through compiler temporaries. The
//! source operand decides move/copy. MIR may consume the scratch local
//! with Move even when it was filled by copying a named binding.
use super::*;

// Only called for the compiler's Iterator::next desugaring. Follow
// its actual mutable reference, including the compiler's reborrow.
pub(super) fn iterator(mir: &Body<'_>, at: Location, mut l: Local) -> Option<Local> {
    for stmt in mir[at.block].statements[..at.statement_index].iter().rev() {
        let StatementKind::Assign(a) = &stmt.kind else {
            continue;
        };
        if a.0.local != l {
            continue;
        }
        if a.0.as_local() != Some(l) {
            return None;
        }
        let Rvalue::Ref(_, BorrowKind::Mut { .. }, q) = a.1 else {
            return None;
        };
        if let Some(iter) = q.as_local() {
            return Some(iter);
        }
        if !matches!(&q.projection[..], [ProjectionElem::Deref]) {
            return None;
        }
        l = q.local;
    }
    None
}

impl<'tcx> Compiler<'_, 'tcx> {
    // Destructuring a caller argument is lowered to a prefix of
    // assignments from the otherwise unnamed MIR parameter. Require
    // that exact field, before any call or modification of the argument.
    pub(super) fn pattern(
        &self,
        at: Location,
        dest: &Named,
        rv: &Rvalue<'tcx>,
    ) -> Option<PatternField> {
        if at.block != START_BLOCK || self.raw.mir.closure_body || !dest.id.projection.is_empty() {
            return None;
        }
        let (p, borrowed) = match rv {
            Rvalue::Use(op) => (op.place()?, false),
            Rvalue::Ref(_, BorrowKind::Shared | BorrowKind::Mut { .. }, q) => (*q, true),
            _ => return None,
        };
        if !self.mir.args_iter().any(|l| l == p.local)
            || self.raw.mir.names.contains_key(&p.local.as_u32())
        {
            return None;
        }
        let (indirect, f) = match &p.projection[..] {
            [ProjectionElem::Field(f, _)] => (false, *f),
            [ProjectionElem::Deref, ProjectionElem::Field(f, _)] => (true, *f),
            _ => return None,
        };
        if self.mir[at.block].statements[..at.statement_index]
            .iter()
            .any(|s| matches!(&s.kind,StatementKind::Assign(a) if a.0.local==p.local))
        {
            return None;
        }
        let ty = self.mir.local_decls[p.local].ty;
        let product = if indirect {
            let ty::Ref(_, inner, _) = ty.kind() else {
                return None;
            };
            *inner
        } else {
            ty
        };
        let field = match product.kind() {
            ty::Tuple(_) => f.index().to_string(),
            ty::Adt(d, _) if d.is_struct() => d.non_enum_variant().fields[f].name.to_string(),
            _ => return None,
        };
        Some(PatternField {
            source: PlaceId::new(self.tcx, p),
            arg: p.local.index(),
            field,
            indirect,
            borrowed,
        })
    }
    fn classify(
        &self,
        op: &Operand<'tcx>,
        source: Named,
        to: Destination,
        operand: usize,
    ) -> Option<Fact> {
        let ty = self
            .tcx
            .erase_and_anonymize_regions(op.ty(self.mir, self.tcx));
        let copy = self
            .tcx
            .type_is_copy_modulo_regions(self.mir.typing_env(self.tcx), ty);
        match op {
            Operand::Copy(_) if copy => Some(Fact::Copy {
                source,
                to,
                operand,
            }),
            Operand::Move(_) if !copy => Some(Fact::Move {
                source,
                to,
                operand,
            }),
            _ => None,
        }
    }

    // The operand is a Some payload from the normal return of
    // Iterator::next. Its local is not the loop's iterator. Require a
    // straight path to the discriminant and the actual selected edge.
    fn item(&self, at: Location, p: Place<'tcx>) -> Option<(Local, Named, Location)> {
        let [ProjectionElem::Downcast(_, v), ProjectionElem::Field(f, _)] = &p.projection[..]
        else {
            return None;
        };
        if f.index() != 0 {
            return None;
        }
        let ty::Adt(adt, _) = self.mir.local_decls[p.local].ty.kind() else {
            return None;
        };
        if !self
            .tcx
            .is_lang_item(adt.variant(*v).def_id, rustc_hir::LangItem::OptionSome)
        {
            return None;
        }
        let &[call] = self.definitions.get(&p.local)?.as_slice() else {
            return None;
        };
        if !self.raw.mir.steps[&loc(call)].for_next {
            return None;
        }
        let TerminatorKind::Call {
            args,
            destination,
            target: Some(t),
            ..
        } = self.term(call)?
        else {
            return None;
        };
        if destination.as_local() != Some(p.local) {
            return None;
        }
        let iter = iterator(self.mir, call, args.first()?.node.place()?.as_local()?)?;
        if !self.iterators.contains(&iter) {
            return None;
        }
        let (switch, edge) = self.branch(at)?;
        self.straight(t.start_location(), switch)?;
        let TerminatorKind::SwitchInt { discr, targets } = self.term(switch)? else {
            return None;
        };
        let tag = discr.place()?.as_local()?;
        let &[test] = self.definitions.get(&tag)?.as_slice() else {
            return None;
        };
        self.straight(t.start_location(), test)?;
        self.straight(test, switch)?;
        let (_, Rvalue::Discriminant(q)) = self.assignment(test)? else {
            return None;
        };
        let value = adt.discriminant_for_variant(self.tcx, *v).val;
        if q.as_local() != Some(p.local) || targets.target_for_value(value) != edge.block {
            return None;
        }
        let source = Named {
            id: PlaceId::new(self.tcx, p),
            name: "the item from this iterator".into(),
            ty: self.category(p.ty(self.mir, self.tcx).ty),
        };
        Some((iter, source, call))
    }

    // If the destination is anonymous or the staging chain cannot
    // be proved, retain just the operand's effect on its source. This
    // is a separate, weaker answer and loses to a proven arrow.
    pub(super) fn outgoing(
        &self,
        at: Location,
        p: &PlaceId,
        slot: &SourceSlot,
    ) -> Option<(Fact, usize)> {
        let mut operands = Vec::new();
        if let Some((_, rv)) = self.assignment(at) {
            match rv {
                Rvalue::Use(op) | Rvalue::Cast(_, op, _) => operands.push(op),
                Rvalue::Aggregate(_, ops) => operands.extend(ops.iter()),
                _ => return None,
            }
        } else if let Some(TerminatorKind::Call { args, .. }) = self.term(at) {
            operands.extend(args.iter().map(|arg| &arg.node));
        }
        let mut selected = operands.into_iter().enumerate().filter_map(|(i, op)| {
            let src = self.named(op.place()?)?;
            if !p.contains(&src.id) {
                return None;
            }
            match slot {
                SourceSlot::Place(id) if *id == src.id => {}
                SourceSlot::Operand(k) if *k == i => {}
                _ => return None,
            }
            Some((self.classify(op, src, Destination::Unspecified, i)?, i))
        });
        let first = selected.next()?;
        selected.next().is_none().then_some(first)
    }

    fn supplied(&self, from: &Target, p: Place<'tcx>) -> Option<Named> {
        let source = self.named(p)?;
        // A column may represent the whole enclosing value. Preserve
        // the actual MIR projection in both templates.
        matches!(from,Target::Place(id) if id.contains(&source.id)).then_some(source)
    }
    fn destination(&self, to: &Target, dest: Place<'tcx>) -> Option<Destination> {
        if !self.place_matches(to, dest) {
            return None;
        }
        if *to == Target::Return {
            return Some(Destination::Return);
        }
        Some(Destination::Place(self.named(dest)?))
    }

    fn product(
        &self,
        to: &Target,
        dest: Place<'tcx>,
        kind: &AggregateKind<'tcx>,
        i: usize,
        len: usize,
    ) -> Option<Destination> {
        let root = self.named(dest)?;
        if !root.id.projection.is_empty() {
            return None;
        }
        let direct = self.place_matches(to, dest);
        let mut part = root.id.clone();
        let (field, variant) = match kind {
            AggregateKind::Closure(..) if direct => {
                return Some(Destination::Capture {
                    closure: root,
                    field: i,
                })
            }
            AggregateKind::Array(_) => {
                // MIR aggregate operand order, never the inferred value
                // of a runtime subscript. Keep the whole array out of
                // both styles even when it owns the drawn endpoint.
                let index = ProjectionElem::ConstantIndex {
                    offset: i as u64,
                    min_length: len as u64,
                    from_end: false,
                };
                let element = dest.project_deeper(&[index], self.tcx);
                if !direct && !self.place_matches(to, element) {
                    return None;
                }
                return Some(Destination::Place(self.named(element)?));
            }
            AggregateKind::Tuple => (i.to_string(), None),
            AggregateKind::Adt(id, v, _, _, None) => {
                let adt = self.tcx.adt_def(*id);
                let variant = adt.variant(*v);
                let field = variant
                    .fields
                    .get(rustc_abi::FieldIdx::from_usize(i))?
                    .name
                    .to_string();
                let name = adt.is_enum().then(|| {
                    part.projection
                        .push(crate::facts::EndProjection::Downcast(v.index()));
                    variant.name.to_string()
                });
                (field, name)
            }
            _ => return None,
        };
        part.projection.push(crate::facts::EndProjection::Field(i));
        if !direct && !matches!(to,Target::Place(p) if *p==part) {
            return None;
        }
        Some(Destination::Field {
            root,
            field,
            variant,
        })
    }

    // A linear normal run and the first actual use. A replacement
    // drop or bounds check can intervene. A call may intervene only
    // for a local whose address never escapes into another operation.
    pub(super) fn consumer(&self, start: Location, p: Place<'tcx>) -> Option<Location> {
        let l = p.as_local()?;
        if self.mir.local_decls[l].is_user_variable()
            || self.raw.mir.names.contains_key(&l.as_u32())
            || self.definitions.get(&l)?.as_slice() != [start]
            || l.index() <= self.mir.arg_count
        {
            return None;
        }
        let mut at = start;
        for _ in 0..self.next.len() {
            let [next] = self.next.get(&at)?.as_slice() else {
                return None;
            };
            if self.prev.get(next)?.len() != 1 || *next == start {
                return None;
            }
            at = *next;
            let s = &self.raw.mir.steps[&loc(at)];
            let n = s.operands.iter().filter(|o| o.0 == l.as_u32()).count();
            if n > 0 {
                return (n == 1
                    && s.inputs
                        .iter()
                        .filter(|i| {
                            i.local == l.as_u32()
                                && i.path == "_"
                                && matches!(i.mode.as_str(), "move" | "copy")
                        })
                        .count()
                        == 1)
                    .then_some(at);
            }
            if s.defs.contains(&l.as_u32()) || s.uses.contains(&l.as_u32()) {
                return None;
            }
            match self.term(at) {
                None
                | Some(
                    TerminatorKind::Drop { .. }
                    | TerminatorKind::Goto { .. }
                    | TerminatorKind::Assert { .. },
                ) => {}
                Some(TerminatorKind::Call {
                    target: Some(_), ..
                }) if !self.raw.mir.exposed.contains_key(&l.as_u32()) => {}
                _ => return None,
            }
        }
        None
    }
    // Standard formatting lowers to a tuple of references, followed by
    // reborrows of individual fields. Verify the exact tuple slot and
    // the compiler's FormatArgument type, even when several expressions
    // on one line refer to the same source. The expansion alone cannot
    // establish this relationship (e.g. a nested method argument).
    pub(super) fn formatting(&self, at: Location, loan: &Loan) -> Option<FormatUse> {
        if loan.kind != LoanKind::Shared || loan.receiver.is_some() {
            return None;
        }
        let (p, Rvalue::Ref(_, BorrowKind::Shared, _)) = self.assignment(at)? else {
            return None;
        };
        let packed = self.consumer(at, *p)?;
        let (tuple, Rvalue::Aggregate(kind, fields)) = self.assignment(packed)? else {
            return None;
        };
        let l = tuple.as_local()?;
        if !matches!(**kind, AggregateKind::Tuple)
            || self.definitions.get(&l)?.as_slice() != [packed]
            || self.raw.mir.exposed.contains_key(&l.as_u32())
        {
            return None;
        }
        // The macro can give its internal tuple a debug binding. Use
        // its expansion identity, never the spelling of that binding.
        let mac = self.mir.local_decls[l]
            .source_info
            .span
            .macro_backtrace()
            .filter_map(|e| e.macro_def_id)
            .find_map(|id| {
                ["print", "println", "eprint", "eprintln", "format"]
                    .into_iter()
                    .find(|name| {
                        self.tcx.is_diagnostic_item(
                            rustc_span::Symbol::intern(&format!("{name}_macro")),
                            id,
                        )
                    })
            })?;
        let field = fields.iter().position(|op| op.place() == Some(*p))?;
        let mut cursor = packed;
        for _ in 0..256 {
            let [next] = self.next.get(&cursor)?.as_slice() else {
                return None;
            };
            if self.prev.get(next)?.len() != 1 || *next == packed {
                return None;
            }
            cursor = *next;
            if let Some((tmp, Rvalue::Ref(_, BorrowKind::Shared, src))) = self.assignment(cursor) {
                if src.local == l
                    && matches!(&src.projection[..],
                    [ProjectionElem::Field(f,_),ProjectionElem::Deref] if f.index()==field)
                {
                    let builder = self.consumer(cursor, *tmp)?;
                    let TerminatorKind::Call {
                        args,
                        destination,
                        func,
                        ..
                    } = self.term(builder)?
                    else {
                        return None;
                    };
                    let [arg] = &args[..] else { return None };
                    let adt = destination.ty(self.mir, self.tcx).ty.ty_adt_def()?;
                    let (id, _) = func.const_fn_def()?;
                    if arg.node.place() != Some(*tmp)
                        || !self
                            .tcx
                            .is_lang_item(adt.did(), rustc_hir::LangItem::FormatArgument)
                        || id.is_local()
                        || !self.live_since(at, loan.index, loan.region, builder)
                    {
                        return None;
                    }
                    return Some(FormatUse {
                        mac: mac.to_owned(),
                        field,
                        packed: format!("{packed:?}"),
                        reborrow: format!("{cursor:?}"),
                        builder: format!("{builder:?}"),
                    });
                }
            }
            if self.raw.mir.steps[&loc(cursor)].defs.contains(&l.as_u32()) {
                return None;
            }
        }
        None
    }
    // A fresh reference can be built in a scratch local, then put
    // straight into a tuple/struct. This names its original recipient,
    // never its current owner or the value of a dynamic subscript.
    pub(super) fn recipient(
        &self,
        issue: Location,
        end: Location,
        kind: LoanKind,
    ) -> Option<Named> {
        let (scratch, Rvalue::Ref(..)) = self.assignment(issue)? else {
            return None;
        };
        let store = self.consumer(issue, *scratch)?;
        self.straight(store, end)?;
        let (root, Rvalue::Aggregate(agg, ops)) = self.assignment(store)? else {
            return None;
        };
        if !matches!(agg.as_ref(), AggregateKind::Tuple | AggregateKind::Adt(..)) {
            return None;
        }
        let i = ops.iter().position(|op| op.place() == Some(*scratch))?;
        let mut field = PlaceId::local(root.as_local()?);
        field.projection.push(crate::facts::EndProjection::Field(i));
        let field = self.named(state::State::product_place(self, &field)?)?;
        if !matches!(
            (kind, field.ty),
            (LoanKind::Mutable, Category::MutRef) | (LoanKind::Shared, Category::SharedRef)
        ) {
            return None;
        }
        Some(field)
    }
    pub(super) fn invocation(&self, at: Location, func: &Operand<'tcx>) -> bool {
        let Some((id, _)) = func.const_fn_def() else {
            return false;
        };
        let Some(trait_id) = self.tcx.trait_of_assoc(id) else {
            return false;
        };
        let lang = self.tcx.lang_items();
        let Some(TerminatorKind::Call { args, .. }) = self.term(at) else {
            return false;
        };
        let Some(arg) = args.first() else {
            return false;
        };
        let ty = arg.node.ty(self.mir, self.tcx);
        if Some(trait_id) == lang.fn_once_trait() {
            return ty.is_closure();
        }
        let ty::Ref(_, inner, m) = ty.kind() else {
            return false;
        };
        inner.is_closure()
            && Some(trait_id)
                == if m.is_mut() {
                    lang.fn_mut_trait()
                } else {
                    lang.fn_trait()
                }
    }

    // The second ABI operand of Fn::call is the arguments tuple,
    // not parameter 2 of the source closure.
    fn call_input(&self, at: Location, func: &Operand<'tcx>, i: usize) -> Option<Destination> {
        if self.invocation(at, func) {
            return (i == 0).then(|| Destination::Invocation {
                at: format!("{at:?}"),
            });
        }
        Some(Destination::Call {
            callee: self.callee(at, func)?,
            argument: i + 1,
            at: format!("{at:?}"),
        })
    }

    fn capture_call(
        &self,
        start: Location,
        dest: Place<'tcx>,
        kind: &AggregateKind<'tcx>,
        field: usize,
        to: &Target,
    ) -> Option<(Destination, Location)> {
        if !matches!(kind, AggregateKind::Closure(..)) {
            return None;
        }
        let call = self.consumer(start, dest)?;
        if *to != Target::Call(call) {
            return None;
        }
        let TerminatorKind::Call { func, args, .. } = self.term(call)? else {
            return None;
        };
        let argument = args.iter().position(|op| op.node.place() == Some(dest))? + 1;
        let callee = self.callee(call, func)?;
        Some((
            Destination::CapturedArgument {
                at: format!("{call:?}"),
                callee,
                argument,
                field,
            },
            call,
        ))
    }

    fn via(&self, start: Location, p: Place<'tcx>, to: &Target) -> Option<(Destination, Location)> {
        let at = self.consumer(start, p)?;
        let dest = if let Some(TerminatorKind::Call { func, args, .. }) = self.term(at) {
            if *to != Target::Call(at) {
                return None;
            }
            let i = args.iter().position(|a| a.node.place() == Some(p))?;
            self.call_input(at, func, i)?
        } else {
            let (dest, rv) = self.assignment(at)?;
            match rv {
                Rvalue::Use(op) if op.place() == Some(p) => self.destination(to, *dest)?,
                Rvalue::Aggregate(kind, ops) => {
                    let i = ops.iter().position(|o| o.place() == Some(p))?;
                    self.product(to, *dest, kind, i, ops.len())?
                }
                _ => return None,
            }
        };
        Some((dest, at))
    }

    pub(super) fn transfer(
        &self,
        at: Location,
        from: &Target,
        to: &Target,
        slot: Option<usize>,
        r: &Request,
    ) -> Option<(Fact, usize, Vec<Location>)> {
        let mut route = vec![at];
        if let Some((dest, rv)) = self.assignment(at) {
            if let Rvalue::Ref(_, _, p) = rv {
                let loan = self.at_issue(at)?;
                if self.supplied(from, *p)? != loan.source {
                    return None;
                }
                if let Some(k) = loan.index {
                    if !matches!(
                        self.bwf
                            .borrow_set
                            .location_map()
                            .get_index(k)?
                            .1
                            .activation_location(),
                        TwoPhaseActivation::NotTwoPhase
                    ) {
                        return None;
                    }
                }
                let target = if loan.receiver.is_some() && self.place_matches(to, *dest) {
                    None
                } else {
                    let (target, at) = self.via(at, *dest, to)?;
                    if !matches!(
                        target,
                        Destination::Invocation { .. }
                            | Destination::Capture { .. }
                            | Destination::Call { .. }
                            | Destination::Field { .. }
                            | Destination::Place(_)
                    ) {
                        return None;
                    }
                    route.push(at);
                    Some(target)
                };
                return Some((
                    Fact::Borrow {
                        loan,
                        to: target,
                        formatting: None,
                    },
                    0,
                    route,
                ));
            }
            let (op, i, destination) = match rv {
                Rvalue::Use(o) => {
                    let target = if let Some(d) = self.destination(to, *dest) {
                        d
                    } else {
                        let (d, consumer) = self.via(at, *dest, to)?;
                        route.push(consumer);
                        d
                    };
                    (o, 0, target)
                }
                Rvalue::Aggregate(kind, ops) => {
                    let mut matches = ops.iter().enumerate().filter(|(i, o)| {
                        slot.is_none_or(|n| n == *i)
                            && o.place().is_some_and(|p| self.supplied(from, p).is_some())
                    });
                    let (i, o) = matches.next()?;
                    if matches.next().is_some() {
                        return None;
                    }
                    let target = if let Some(target) = self.product(to, *dest, kind, i, ops.len()) {
                        target
                    } else {
                        let (d, call) = self.capture_call(at, *dest, kind, i, to)?;
                        route.push(call);
                        d
                    };
                    (o, i, target)
                }
                _ => return None,
            };
            if slot.is_some_and(|s| s != i) {
                return None;
            }
            let p = op.place()?;
            let source = if let Some(s) = self.supplied(from, p) {
                s
            } else {
                let (iter, s, call) = self.item(at, p)?;
                if *from != Target::Place(PlaceId::local(iter)) {
                    return None;
                }
                route.insert(0, call);
                s
            };
            return Some((self.classify(op, source, destination, i)?, i, route));
        }
        let TerminatorKind::Call {
            func,
            args,
            destination,
            target,
            ..
        } = self.term(at)?
        else {
            return None;
        };
        let callee = self.callee(at, func)?;
        if *from == Target::Call(at)
            && matches!(r.domain.witness,MarkWitness::Edge(a,z) if a==at && Some(z.block)==*target && z.statement_index==0)
        {
            let (dest, reborrow) = if self.place_matches(to, *destination) {
                (self.named(*destination)?, false)
            } else {
                let Target::Place(id) = to else { return None };
                let first = target.as_ref()?.start_location();
                if let Some((p, rv)) = self.assignment(first).filter(|(p, rv)| {
                    self.place_matches(to, *p) && self.from_result(first, rv) == Some(at)
                }) {
                    route.push(first);
                    (self.named(*p)?, matches!(rv, Rvalue::Ref(..)))
                } else {
                    let (d, last) = self.via(at, *destination, to)?;
                    route.push(last);
                    match d {
                        Destination::Place(place) => (place, false),
                        Destination::Field { variant: None, .. } if !id.projection.is_empty() => {
                            let exact = state::State::product_place(self, id)?;
                            (self.named(exact)?, false)
                        }
                        _ => return None,
                    }
                }
            };
            return Some((
                Fact::Result {
                    callee,
                    dest,
                    reborrow,
                },
                0,
                route,
            ));
        }
        if *to != Target::Call(at) {
            return None;
        }
        let i = slot?;
        let op = &args.get(i)?.node;
        let p = op.place()?;
        let dest = self.call_input(at, func, i)?;
        Some((
            self.classify(op, self.supplied(from, p)?, dest, i)?,
            i,
            route,
        ))
    }
}
