//! A call's completion and a use of its result are different points.
//! Identify the result slot by the normal successor of this call,
//! including for an implicit reborrow of a deref/index result.
use super::*;

impl<'tcx> Compiler<'_, 'tcx> {
    // Only str::eq with a compiler string constant. This receipt
    // serves both the transfer of a result and the tested edge.
    pub(super) fn tested_string(
        &self,
        func: &Operand<'tcx>,
        q: Place<'tcx>,
        arg: &Operand<'tcx>,
    ) -> Option<String> {
        let (id, _) = func.const_fn_def()?;
        if self.tcx.trait_of_assoc(id)? != self.tcx.lang_items().eq_trait()?
            || self.tcx.opt_item_name(id)?.as_str() != "eq"
            || !matches!(q.ty(self.mir, self.tcx).ty.kind(), ty::Str)
        {
            return None;
        }
        let Operand::Constant(c) = arg else {
            return None;
        };
        if !matches!(c.const_.ty().kind(),ty::Ref(_,t,m) if !m.is_mut() && matches!(t.kind(),ty::Str))
        {
            return None;
        }
        let bytes = match c.const_ {
            Const::Val(value, _) => value.try_get_slice_bytes_for_diagnostics(self.tcx)?,
            Const::Ty(_, value) => value.try_to_value()?.try_to_raw_bytes(self.tcx)?,
            _ => return None,
        };
        let text = std::str::from_utf8(bytes).ok()?;
        if text.len() > 24 || !text.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
            return None;
        }
        Some(text.to_owned())
    }

    pub(super) fn result_name(&self, at: Location, func: &Operand<'tcx>) -> Option<String> {
        if self.mir.source_info(at).span.from_expansion() {
            if let Some(writer) = self.writer(at) {
                return Some(writer.into());
            }
            if let Some(build) = self.store_origin(at) {
                match build {
                    StoreOrigin::Vector { .. } => return Some("vec!".into()),
                    StoreOrigin::Formatted { .. } => return Some("format!".into()),
                    _ => (),
                }
            }
            if self.tcx.is_lang_item(
                func.const_fn_def()?.0,
                rustc_hir::LangItem::TryTraitFromResidual,
            ) {
                return Some("FromResidual::from_residual".into());
            }
            if let Some((ItemOrigin::Call { callee, .. }, _)) = self.from_call(at) {
                return Some(callee);
            }
            return None;
        }
        self.callee(at, func)
            .or_else(|| self.item_call(at, func))
            .or_else(|| {
                let var = func.place()?;
                if !matches!(var.ty(self.mir, self.tcx).ty.kind(), ty::FnPtr(..)) {
                    return None;
                }
                Some("the function pointer call".into())
            })
    }
    // Indexing, assertion macros and string patterns can pass
    // reborrows of the very same result to multiple consumers.
    // Prove each operand separately. A use can be conditional even
    // when production of the checked result is unconditional.
    pub(super) fn result_operand(
        &self,
        at: Location,
        dest: Place<'tcx>,
        callee: &str,
        g: &ResultUse,
    ) -> Option<(Fact, Vec<Location>)> {
        let next = g.consumer?;
        let borrow = g.borrow?;
        if g.store.is_some()
            || !self.reachable.contains(&next)
            || !dest.ty(self.mir, self.tcx).ty.is_ref()
            || dest.as_local().is_none()
            || PlaceId::new(self.tcx, self.tcx.mk_place_deref(dest)) != g.selected
        {
            return None;
        }
        let TerminatorKind::Call { func, args, .. } = self.term(next)? else {
            return None;
        };
        let consumer = format!("{next:?}");
        let selected = g.selected.clone();
        if self.mir.source_info(next).span.from_expansion() && borrow == "shared" {
            if let Some(issue) = self.follow_reborrow(at, dest) {
                let (_, Rvalue::Ref(_, BorrowKind::Shared, base)) = self.assignment(issue)? else {
                    return None;
                };
                if PlaceId::new(self.tcx, *base) != selected
                    || self.prior_value(dest, issue, true) != Some(at)
                {
                    return None;
                }
                let mut candidates = args.iter().enumerate().filter_map(|(i, arg)| {
                    let passed = PlaceId::new(self.tcx, arg.node.place()?);
                    let goal = Demand {
                        read: issue,
                        at: next,
                        source_side: true,
                        operand: Some(0),
                        argument: Some(i),
                        staged: false,
                        alternative: false,
                        boxed: None,
                        carried: None,
                        selection: None,
                        index: 0,
                        row: 0,
                        receipt: false,
                    };
                    let (d, route) = self.assertion_delivery(&goal)?;
                    let Parcel::Assertion {
                        mac,
                        operand: side,
                        failure,
                        ..
                    } = d.parcel?
                    else {
                        return None;
                    };
                    if d.definitions != [at]
                        || d.input.as_ref() != Some(&selected)
                        || route.first() != Some(&at)
                        || route.last() != Some(&next)
                        || !route.contains(&issue)
                    {
                        return None;
                    }
                    let mode = RelayMode::Compared {
                        mac,
                        side,
                        failure,
                        selected: selected.clone(),
                        consumer: consumer.clone(),
                    };
                    Some((
                        Fact::Relay {
                            mode,
                            argument: i + 1,
                            callee: callee.into(),
                            receiver: format!("{mac}!"),
                            passed,
                        },
                        route,
                    ))
                });
                if let Some(proof) = candidates.next() {
                    return candidates.next().is_none().then_some(proof);
                }
            }
        }
        let arg = &args.first()?.node;
        self.passing(arg)?;
        let p = arg.place()?;
        let issue = self.relay_def(p, next)?;
        let (out, Rvalue::Ref(r, k, q)) = self.assignment(issue)? else {
            return None;
        };
        if p != *out
            || !matches!(r.kind(), ty::ReVar(_))
            || PlaceId::new(self.tcx, *q) != selected
            || self.prior_value(dest, issue, true) != Some(at)
            || self.consumer(issue, p) != Some(next)
        {
            return None;
        }
        let (mode, receiver) = if self.invocation_kind(next, func) == Some(InvocationKind::Closure)
        {
            let kind = match (borrow, k) {
                ("shared", BorrowKind::Shared) => LoanKind::Shared,
                (
                    "mut",
                    BorrowKind::Mut {
                        kind: MutBorrowKind::Default,
                    },
                ) => LoanKind::Mutable,
                (
                    "mut",
                    BorrowKind::Mut {
                        kind: MutBorrowKind::TwoPhaseBorrow,
                    },
                ) if self.activated_input(issue, p) => LoanKind::Mutable,
                _ => return None,
            };
            self.run(at, next)?;
            (
                RelayMode::Invoked {
                    kind,
                    selected,
                    consumer,
                },
                "the closure call".into(),
            )
        } else {
            if borrow != "shared" || !matches!(k, BorrowKind::Shared) || args.len() != 2 {
                return None;
            }
            (
                RelayMode::Tested {
                    literal: self.tested_string(func, *q, &args[1].node)?,
                    selected,
                    consumer,
                },
                "eq".into(),
            )
        };
        let passed = PlaceId::new(self.tcx, p);
        Some((
            Fact::Relay {
                mode,
                argument: 1,
                callee: callee.into(),
                receiver,
                passed,
            },
            vec![at, issue, next],
        ))
    }

    pub(super) fn receipt(
        &self,
        at: Location,
        dest: Place<'tcx>,
        callee: &str,
        g: &ResultUse,
    ) -> Option<(Fact, Vec<Location>)> {
        let slot = PlaceId::new(self.tcx, dest);
        if !slot.contains(&g.selected) {
            return None;
        }
        if let Some(store) = g.store.filter(|s| *s != at) {
            if slot != g.selected || g.borrow.is_some() || self.first_after(at, dest) != Some(store)
            {
                return None;
            }
            let (out, r) = self.assignment(store)?;
            let (op, part) = match r {
                Rvalue::Use(op) if op.place() == Some(dest) => (op, None),
                Rvalue::Aggregate(k, ops) => {
                    let mut all = ops
                        .iter()
                        .enumerate()
                        .filter(|(_, o)| o.place() == Some(dest));
                    let (i, op) = all.next()?;
                    if all.next().is_some() {
                        return None;
                    }
                    (op, Some(self.component(k, i, ops.len())?))
                }
                _ => return None,
            };
            self.passing(op)?;
            let mut dest = self.receiving_place(*out)?;
            if let Some(piece) = part {
                piece.project(&mut dest.id, &mut dest.name);
                dest.components.push(piece);
                dest.ty = self.category(op.ty(self.mir, self.tcx));
            }
            return Some((
                Fact::Result {
                    dest,
                    callee: callee.into(),
                    via: ResultPath::Prepared { slot, store },
                },
                vec![at, store],
            ));
        }
        let next = g.consumer?;
        self.run(at, next)?;
        let TerminatorKind::Call { func, args, .. } = self.term(next)? else {
            return None;
        };
        if self.invocation(next, func) {
            return None;
        }
        let receiver = self.callee(next, func)?;
        let mut matches = args.iter().enumerate().filter_map(|(arg, o)| {
            let p = o.node.place()?;
            let mut route = vec![at];
            let how = self.passing(&o.node)?;
            let mode = if slot == g.selected && p == dest && g.borrow.is_none() {
                if self.consumer(at, dest) != Some(next) {
                    return None;
                }
                RelayMode::Direct(how)
            } else {
                let issue = self.prior(p, next)?;
                let (q, Rvalue::Ref(region, kind, source)) = self.assignment(issue)? else {
                    return None;
                };
                if self.consumer(issue, p) != Some(next)
                    || *q != p
                    || source.projection[..] != [ProjectionElem::Deref]
                    || Some(source.local) != dest.as_local()
                    || !dest.ty(self.mir, self.tcx).ty.is_ref()
                    || PlaceId::new(self.tcx, *source) != g.selected
                    || self.prior(dest, issue) != Some(at)
                    || !matches!(region.kind(), ty::ReVar(_))
                {
                    return None;
                }
                let kind = match (kind, g.borrow) {
                    (BorrowKind::Shared, Some("shared")) => LoanKind::Shared,
                    (
                        BorrowKind::Mut {
                            kind: MutBorrowKind::Default,
                        },
                        Some("mut"),
                    ) => LoanKind::Mutable,
                    (
                        BorrowKind::Mut {
                            kind: MutBorrowKind::TwoPhaseBorrow,
                        },
                        Some("mut"),
                    ) if self.activated_input(issue, *q) => LoanKind::Mutable,
                    _ => return None,
                };
                route.push(issue);
                RelayMode::Lent { kind, deref: true }
            };
            route.push(next);
            Some((
                Fact::Relay {
                    mode,
                    callee: callee.into(),
                    receiver: receiver.clone(),
                    argument: arg + 1,
                    passed: PlaceId::new(self.tcx, p),
                },
                route,
            ))
        });
        let only = matches.next()?;
        matches.next().is_none().then_some(only)
    }
}

impl<'tcx> Compiler<'_, 'tcx> {
    // Invert each intermediate product or implicit reborrow.
    // The result itself is identified by the actual defining call
    // at the end of the walk. No inference from source coordinates.
    fn result_source(
        &self,
        mut p: Place<'tcx>,
        g: &Portion,
    ) -> Option<(Place<'tcx>, Vec<Location>)> {
        let mut at = g.read;
        let mut route = vec![at];
        while route.len() < 32 {
            let indirect = p.is_indirect();
            let slot = if indirect {
                let i = p
                    .projection
                    .iter()
                    .position(|e| matches!(e, ProjectionElem::Deref))?;
                Place {
                    local: p.local,
                    projection: self.tcx.mk_place_elems(&p.projection[..i]),
                }
            } else {
                p
            };
            let def = if indirect
                && slot.as_local().is_some()
                && slot.ty(self.mir, self.tcx).ty.is_raw_ptr()
            {
                self.relay_def(slot, at)?
            } else if indirect && slot.as_local().is_some() {
                self.prior_value(slot, at, true)?
            } else {
                self.relay_def(slot, at)?
            };
            if route.contains(&def) {
                return None;
            }
            route.push(def);
            if def == g.call {
                route.reverse();
                return (PlaceId::new(self.tcx, p) == g.selected).then_some((p, route));
            }
            let q = if indirect && slot.as_local().is_none() {
                let (q, _) = self.unpack(slot, def)?;
                q.project_deeper(&p.projection[slot.projection.len()..], self.tcx)
            } else if indirect {
                let [ProjectionElem::Deref, tail @ ..] = &p.projection[..] else {
                    return None;
                };
                if let (
                    dest,
                    Rvalue::Ref(
                        region,
                        BorrowKind::Shared
                        | BorrowKind::Mut {
                            kind: MutBorrowKind::Default,
                        },
                        src,
                    ),
                ) = self.assignment(def)?
                {
                    if *dest != slot || !matches!(region.kind(), ty::ReVar(_)) {
                        return None;
                    }
                    src.project_deeper(tail, self.tcx)
                } else {
                    let (q, _) = self.unpack(slot, def)?;
                    if q.is_indirect() {
                        return None;
                    }
                    q.project_deeper(&p.projection[..], self.tcx)
                }
            } else {
                self.unpack(p, def)?.0
            };
            if self
                .tcx
                .erase_and_anonymize_regions(q.ty(self.mir, self.tcx).ty)
                != self
                    .tcx
                    .erase_and_anonymize_regions(p.ty(self.mir, self.tcx).ty)
            {
                return None;
            }
            p = q;
            at = def;
        }
        None
    }

    // A component receipt is witnessed at the actual read. A normal
    // return does not imply that this particular pattern ever matches.
    fn portion(
        &self,
        g: &Portion,
        earlier: &[Proven],
        replay: &mut Option<Option<runtime::Replay<'tcx>>>,
    ) -> Option<(Fact, Vec<Location>, Option<drop_order::Replacement>)> {
        let Portion {
            call,
            read,
            selected,
            borrow,
            target,
            arrow,
            ..
        } = g;
        let TerminatorKind::Call {
            func,
            destination,
            target: Some(bb),
            ..
        } = self.term(*call)?
        else {
            return None;
        };
        let normal = bb.start_location();
        if !self.reachable.contains(read)
            || !self.real_edge(*call, normal)
            || destination.as_local() != Some(selected.local)
        {
            return None;
        }
        let callee = self.result_name(*call, func)?;
        let (out, r) = self.assignment(*read)?;
        let take = |op: &Operand<'tcx>| {
            let p = op.place()?;
            if borrow.is_some() {
                return None;
            }
            let mode = match self.passing(op)? {
                Pass::Move => Extraction::Move,
                Pass::Copy | Pass::ByValue => Extraction::Copy,
            };
            Some((self.result_source(p, g)?, mode))
        };
        let (((p, route), mode), part) = match r {
            Rvalue::Use(o) => (take(o)?, None),
            Rvalue::Aggregate(k, ops) => {
                let mut chosen = ops
                    .iter()
                    .enumerate()
                    .filter_map(|(i, o)| Some((take(o)?, i)));
                let (q, i) = chosen.next()?;
                if chosen.next().is_some() {
                    return None;
                }
                (q, Some((i, self.component(k, i, ops.len())?)))
            }
            Rvalue::Ref(region, kind, p)
                if matches!(region.kind(), ty::ReVar(_))
                    && matches!(
                        (kind, borrow),
                        (BorrowKind::Shared, Some("shared"))
                            | (
                                BorrowKind::Mut {
                                    kind: MutBorrowKind::Default
                                },
                                Some("mut")
                            )
                    ) =>
            {
                ((self.result_source(*p, g)?, Extraction::Borrow), None)
            }
            _ => return None,
        };
        let (skip, root) = if let [ProjectionElem::Deref, ..] = &p.projection[..] {
            let ty = destination.ty(self.mir, self.tcx).ty;
            match ty.kind() {
                ty::Ref(_, inside, _) if inside.is_slice() => {
                    (1, format!("the slice returned by {callee}"))
                }
                ty::Ref(..) => (1, format!("the value behind {callee}’s result")),
                ty::RawPtr(..) => (1, format!("the target of the pointer returned by {callee}")),
                _ => return None,
            }
        } else {
            (0, format!("{callee}’s result"))
        };
        let mut source = self.name_projection(p, skip, root)?;
        // A rest pattern on a returned slice. Keep the precise bounds
        // without repeating "the slice of the slice".
        if let [ProjectionElem::Deref,ProjectionElem::Subslice{from,to:0,from_end:true}]=p.projection[..] {
            if matches!(destination.ty(self.mir,self.tcx).ty.kind(),ty::Ref(_,ty,_) if ty.is_slice()) {
                source.name=format!("{callee}’s result from index {from} onward");
            }
        }
        let mut through = None;
        let mut dest = self.receiving_place(*out).or_else(|| {
            if out.projection.first() == Some(&ProjectionElem::Deref) {
                // The arrow endpoint is the temporary pointer, but
                // the store is through it, following a replacement drop.
                let base = Place::from(out.local);
                if !self.place_matches(target, base)
                    || !matches!(base.ty(self.mir,self.tcx).ty.kind(),ty::Ref(_,_,m) if m.is_mut())
                {
                    return None;
                }
                let mut prev = self
                    .prev
                    .get(read)?
                    .iter()
                    .copied()
                    .filter(|&p| self.real_edge(p, *read));
                let drop = prev.next()?;
                let TerminatorKind::Drop {
                    place,
                    target: success,
                    ..
                } = self.term(drop)?
                else {
                    return None;
                };
                if prev.next().is_some() || success.start_location() != *read || place != out {
                    return None;
                }
                let producer = self.prior_value(base, drop, true)?;
                let (ItemOrigin::Call { callee, .. }, ptr) = self.from_call(producer)? else {
                    return None;
                };
                if ptr != base || self.run(producer, *read).is_none() {
                    return None;
                }
                through = Some((producer, drop));
                return self.name_projection(
                    *out,
                    1,
                    format!("the target of the reference returned by {callee}"),
                );
            }
            let local = out.as_local()?;
            if local.index() <= self.mir.arg_count
                || self.mir.local_decls[local].is_user_variable()
                || self.raw.mir.names.contains_key(&local.as_u32())
            {
                return None;
            }
            Some(Named {
                id: PlaceId::local(local),
                components: vec![],
                name: "a temporary".into(),
                ty: self.category(out.ty(self.mir, self.tcx).ty),
            })
        })?;
        let operand = part.as_ref().map(|(i, _)| *i);
        if let Some((_, piece)) = part {
            piece.project(&mut dest.id, &mut dest.name);
            dest.components.push(piece);
            dest.ty = source.ty;
        }
        let mut route = route;
        let mut replacement = None;
        if let Some((producer, drop)) = through {
            if operand.is_some() || self.run(*call, producer).is_none() {
                return None;
            }
            let direct = [*call, producer, drop, *read];
            match route.as_slice() {
                [a, z] if [*a, *z] == [*call, *read] => {
                    if mode == Extraction::Move {
                        replacement =
                            self.returned_replacement(direct, &source.id, &dest.id, earlier, replay);
                    }
                }
                [a, via, z] if [*a, *z] == [*call, *read] && mode == Extraction::Move => {
                    let (saved, text) = self.staged_field([*call, *via, producer, *read], p)?;
                    let mut old =
                        self.returned_replacement(direct, &saved, &dest.id, earlier, replay)?;
                    old.staged = Some(text);
                    replacement = Some(old);
                }
                _ => return None,
            }
            route.pop();
            route.extend([producer, drop, *read]);
        } else if !self.place_matches(target, *out)
            && !matches!(target,Target::Place(id) if *id==dest.id)
        {
            return None;
        }
        Some((
            Fact::Result {
                callee,
                dest,
                via: ResultPath::Portion {
                    arrow: *arrow,
                    call: *call,
                    normal,
                    source,
                    operand,
                    mode,
                },
            },
            route,
            replacement,
        ))
    }

    pub(super) fn portions(
        &self,
        w: &Unplaced,
        extra: &mut marks::Extra<'_>,
        out: &mut Vec<Proven>,
    ) {
        let body = w.base.body.def_index();
        let stated = out
            .iter()
            .filter_map(|p| match (&p.domain.mark, &p.fact) {
                (MarkRef::Arrow(a), Fact::Result { .. }) => Some(a.0),
                _ => None,
            })
            .collect::<BTreeSet<_>>();
        let mut replay = None;
        for g in &w.portions {
            if stated.contains(&g.arrow) {
                continue;
            }
            let Some((fact, route, replacement)) = self.portion(g, out, &mut replay) else {
                continue;
            };
            let Fact::Result { dest, callee, .. } = &fact else {
                continue;
            };
            let at = g.read;
            let mut domain = w.base.clone();
            domain.witness = MarkWitness::Point(Cut::At(at));
            let node = if let Some(node) = g.node {
                domain.mark = MarkRef::Arrow(claims::ArrowId(g.arrow));
                node
            } else {
                domain.mark = MarkRef::Operand(at);
                let Some(node) = extra.reserve(
                    body,
                    at,
                    g.row,
                    "arrow",
                    "receipt",
                    format!("{callee} → {}", dest.name),
                ) else {
                    continue;
                };
                node
            };

            let arm = self.branch(at);
            let mut evidence = route
                .iter()
                .map(|&x| format!("{x:?} {}", self.raw.mir.steps[&loc(x)].stmt))
                .collect::<Vec<_>>()
                .join(" → ");
            if let Some(old) = &replacement {
                evidence.push_str(&format!(
                    " | old {} at {:?} through {}, retained normal drop bb{} before {at:?}, type dependent={}",
                    old.ty, dest.id, old.via, old.block, old.dependent
                ));
            }
            out.push(Proven {
                execution:Execution { through: replacement.map(Box::new), ..Default::default() },
                node,
                domain,
                fact,
                evidence,
                order: (0, 0, 0),
                arm,
                cue: arm.and_then(|(x, y)| self.cue(x, y)),
                route,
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
