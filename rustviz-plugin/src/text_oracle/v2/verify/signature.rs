use super::*;

impl<'tcx> Compiler<'_, 'tcx> {
    // A compiler-generated result temporary may be immediately reborrowed
    // into a typed binding. Require that exact successful call edge and
    // dereference, with no intervening operation.
    pub(super) fn from_result(&self, at: Location, rv: &Rvalue<'tcx>) -> Option<Location> {
        let tmp = match rv {
            Rvalue::Ref(_, _, p) if matches!(&p.projection[..], [ProjectionElem::Deref]) => p.local,
            Rvalue::Use(o) => o.place()?.as_local()?,
            _ => return None,
        };
        if self.mir.local_decls[tmp].is_user_variable() || !self.mir.local_decls[tmp].ty.is_ref() {
            return None;
        }
        let [pred] = self.prev.get(&at)?.as_slice() else {
            return None;
        };
        match self.term(*pred)? {
            TerminatorKind::Call {
                destination,
                target: Some(t),
                ..
            } if t.start_location() == at && destination.as_local() == Some(tmp) => Some(*pred),
            _ => None,
        }
    }

    // The access proof has already established a live loan in the
    // holder's origin. A call can tie it to the result without that
    // result pointing at this place. Distinguish this case from a
    // direct borrow into a named reference, even for a typed binding.
    pub(super) fn result_holder(&self, proof: &mut Proven) -> Option<Box<Named>> {
        let Fact::Access {
            access: Access::ExclusiveLoan,
            holder,
            place,
            ..
        } = proof.fact()
        else {
            return None;
        };
        if proof.execution.capture_loan.is_some() {
            return None;
        }
        let name = match proof.execution.carriers.as_slice() {
            [] => holder.as_ref()?,
            [(only, _)] => only,
            _ => return None,
        };
        let l = name.id.local;
        if name.ty != Category::MutRef
            || !name.id.projection.is_empty()
            || self.exposed.contains(&l)
            || !self.mir.local_decls[l].is_user_variable()
        {
            return None;
        }
        let &[def] = self.definitions.get(&l)?.as_slice() else {
            return None;
        };
        let call = if let Some((dst, rv)) = self.assignment(def) {
            if dst.as_local() != Some(l) {
                return None;
            }
            self.from_result(def, rv)?
        } else {
            def
        };
        let TerminatorKind::Call {
            func,
            args,
            destination,
            target: Some(normal),
            ..
        } = self.term(call)?
        else {
            return None;
        };
        let span = self.mir.source_info(call).span;
        if !self.reachable.contains(&call)
            || span.is_dummy()
            || span.from_expansion()
            || self.mir[*normal].is_cleanup
            || !self.real_edge(call, normal.start_location())
            || (def == call && destination.as_local() != Some(l))
        {
            return None;
        }
        // Require this exact input and a declared tie between reference
        // types. A returned &mut can also come from a by-value argument
        // whose type carries a lifetime, without a reference parameter.
        let input = if proof.execution.carriers.is_empty() {
            proof.execution.exclusive.as_ref().unwrap_or(place)
        } else {
            place
        };
        let (id, _) = func.const_fn_def()?;
        let sig = self
            .tcx
            .fn_sig(id)
            .instantiate_identity()
            .skip_norm_wip()
            .skip_binder();
        let ty::Ref(result, _, rustc_hir::Mutability::Mut) = sig.output().kind() else {
            return None;
        };
        if result.is_static() || result.is_erased() {
            return None;
        }
        let arg = sig.inputs().iter().zip(args).position(|(formal, actual)| {
            matches!(formal.kind(), ty::Ref(region, _, rustc_hir::Mutability::Mut) if region == result)
                && actual.node.place()
                    .and_then(|p| self.actual(call, p))
                    .is_some_and(|(source, _)| source.id == input.id)
        })?;
        let holder = Box::new(name.clone());
        proof.evidence.push_str(&format!(
            " | {:?} holds the result on the normal edge of {call:?}, tied reference input {} {:?}",
            holder.id,
            arg + 1,
            input.id
        ));
        Some(holder)
    }

    // Map an actual input back through an unambiguous chain of fresh
    // temporaries. The only call crossed is String's lang-item Deref.
    // This identifies an argument, never the referent of the result.
    fn actual(&self, mut at: Location, mut p: Place<'tcx>) -> Option<(Named, Option<Location>)> {
        let mut seen = BTreeSet::new();
        loop {
            if let Some(input) = self.named(p) {
                return Some((input, None));
            }
            let l = p.as_local()?;
            if !seen.insert(l)
                || self.mir.local_decls[l].is_user_variable()
                || !self.mir.local_decls[l].ty.is_ref()
                || self.exposed.contains(&l)
            {
                return None;
            }
            let &[def] = self.definitions.get(&l)?.as_slice() else {
                return None;
            };
            if self.straight(def, at)? == 0 {
                return None;
            }
            p = if let Some((dest, rv)) = self.assignment(def) {
                if dest.as_local() != Some(l) {
                    return None;
                }
                match rv {
                    Rvalue::Ref(_, BorrowKind::Shared | BorrowKind::Mut { .. }, q) => {
                        if let Some(source) = self.named(*q) {
                            return Some((source, Some(def)));
                        }
                        if !matches!(&q.projection[..], [ProjectionElem::Deref]) {
                            return None;
                        }
                        Place::from(q.local)
                    }
                    Rvalue::Use(op) => op.place()?,
                    _ => return None,
                }
            } else {
                let TerminatorKind::Call {
                    args,
                    destination,
                    target: Some(_),
                    ..
                } = self.term(def)?
                else {
                    return None;
                };
                if destination.as_local() != Some(l) || !self.raw.mir.steps[&loc(def)].string_deref
                {
                    return None;
                }
                let [receiver] = &args[..] else { return None };
                receiver.node.place()?
            };
            at = def;
        }
    }

    // A signature is not a duration proof. Independently find the
    // immutable result's last direct use on a linear continuation and
    // require this same issued loan to be continuous through that point.
    fn held(
        &mut self,
        def: Location,
        holder: &Named,
        issue: Location,
        argument: usize,
    ) -> Option<(Fact, String)> {
        let l = holder.id.local;
        if holder.ty == Category::Value
            || !holder.id.projection.is_empty()
            || self.definitions.get(&l)?.as_slice() != [def]
        {
            return None;
        }
        let k = *self.issues.get(&issue)?;
        let loan = self.kind(k)?;
        if !loan.source.id.projection.is_empty() {
            return None;
        }
        let mut at = def;
        for _ in 0..self.next.len() {
            let &[next] = self.next.get(&at)?.as_slice() else {
                return None;
            };
            if self.prev.get(&next)?.len() != 1 || next == def {
                return None;
            }
            at = next;
            if self.last_use(at, &holder.id).is_some() {
                if !self.continuous(k, at) {
                    return None;
                }
                let evidence = format!(
                    "loan {k} from {issue:?} continuous through {at:?} {}",
                    self.raw.mir.steps[&loc(at)].stmt
                );
                return Some((
                    Fact::HeldThrough {
                        loan,
                        second: None,
                        holder: holder.clone(),
                        last: format!("{at:?}"),
                        argument,
                    },
                    evidence,
                ));
            }
        }
        None
    }
    // A release may be folded onto the column of an input
    // rather than its lifetime-tied result. Require the actual
    // reborrow of that result, the sole formal reference, the same
    // declared output lifetime and both independent NLL exits.
    // A signature never proves the identity of a referent.
    pub(super) fn linked_end(
        &self,
        p: &PlaceId,
        issue: Location,
        at: Location,
        to: Location,
    ) -> Option<EndLink> {
        let (_, Rvalue::Ref(_, _, source)) = self.assignment(issue)? else {
            return None;
        };
        if source.projection[..] != [ProjectionElem::Deref] || self.exposed.contains(&source.local)
        {
            return None;
        }
        let &[call] = self.definitions.get(&source.local)?.as_slice() else {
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
        if destination.as_local() != Some(source.local) || args.len() != 1 {
            return None;
        }
        self.straight(call, issue)?;
        let result = self.named(*destination)?;
        let (id, _) = func.const_fn_def()?;
        let sig = self
            .tcx
            .fn_sig(id)
            .instantiate_identity()
            .skip_norm_wip()
            .skip_binder();
        let [formal] = sig.inputs() else { return None };
        let (ty::Ref(a, ..), ty::Ref(b, ..)) = (formal.kind(), sig.output().kind()) else {
            return None;
        };
        if a != b || a.is_static() || a.is_erased() {
            return None;
        }
        let arg = args[0].node.place()?;
        let (actual, Some(parent)) = self.actual(call, arg)? else {
            return None;
        };
        let input = self.at_issue(parent)?;
        if !p.contains(&input.source.id)
            || input.source != actual
            || parent == issue
            || !self.ends(parent, &input, at, to)
        {
            return None;
        }
        let (temp, _) = self.assignment(parent)?;
        if *temp != arg || self.consumer(parent, arg) != Some(call) {
            return None;
        }
        Some(EndLink::Signature {
            input,
            result,
            call: format!("{call:?}"),
            callee: self.callee(call, func)?,
        })
    }

    pub(super) fn signatures(
        &mut self,
        at: Location,
        def: Location,
        dest: &Named,
        answer: &mut impl FnMut(Fact, usize, usize, String),
    ) {
        let Some(TerminatorKind::Call { func, args, .. }) = self.term(at) else {
            return;
        };
        let Some((id, _)) = func.const_fn_def() else {
            return;
        };
        let Some(callee) = self.callee(at, func) else {
            return;
        };
        // Compare declared regions before substituting actuals. Two
        // different regions instantiated with the same lifetime are not
        // a tie. Neither an outlives bound nor a signature tie by itself
        // establishes a returned referent or an NLL endpoint.
        let declared = self
            .tcx
            .fn_sig(id)
            .instantiate_identity()
            .skip_norm_wip();
        let sig = declared.skip_binder();
        let mut checks = vec![];
        let mut ties = vec![];
        let method = self
            .tcx
            .opt_associated_item(id)
            .is_some_and(|item| item.is_method());
        for (i, (formal, arg)) in sig.inputs().iter().zip(args).enumerate() {
            let ty::Ref(region, ..) = formal.kind() else {
                continue;
            };
            if region.is_static() || region.is_erased() {
                continue;
            }
            let tied = match sig.output().kind() {
                ty::Ref(other, ..) => region == other,
                ty::Adt(_, params) => params.iter().any(|p| p.as_region() == Some(*region)),
                _ => false,
            };
            let Some(actual) = arg.node.place() else {
                continue;
            };
            if !tied || !actual.ty(self.mir, self.tcx).ty.is_ref() {
                continue;
            }
            let mapped = self.actual(at, actual);
            if let Some((_, Some(issue))) = &mapped {
                checks.push((i, *issue))
            }
            ties.push((i, PlaceId::new(self.tcx, actual), mapped.map(|x| x.0)));
        }
        // Pair only equalities to the *same* output region, with two
        // independently mapped inputs in their formal argument order.
        let pair = !method
            && sig.inputs().len() == 2
            && sig.output().is_ref()
            && matches!(&ties[..],[(0,_,Some(a)),(1,_,Some(b))] if a.id!=b.id && a.name!=b.name);
        let second = if pair {
            ties.pop().and_then(|(_, id, n)| n.map(|input| (id, input)))
        } else {
            None
        };
        for (i, actual, input) in ties {
            let evidence = format!(
                "{at:?} {} {} argument {} = {actual:?}, second={second:?}",
                self.tcx.def_path_str(id),
                Ty::new_fn_ptr(self.tcx, declared),
                i + 1
            );
            answer(
                Fact::Signature {
                    call: at,
                    callee: callee.clone(),
                    argument: i + 1,
                    dest: dest.clone(),
                    actual,
                    input,
                    second: second.clone(),
                    receiver: i == 0 && method,
                },
                4,
                i,
                evidence,
            );
        }
        let mut durations = checks
            .into_iter()
            .filter_map(|(i, issue)| {
                let (proof, evidence) = self.held(def, dest, issue, i + 1)?;
                Some((i, proof, evidence))
            })
            .collect::<Vec<_>>();
        if pair {
            if let [(
                0,
                Fact::HeldThrough {
                    second,
                    last: first,
                    ..
                },
                evidence,
            ), (
                1,
                Fact::HeldThrough {
                    loan, last: other, ..
                },
                extra,
            )] = durations.as_mut_slice()
            {
                if first == other {
                    *second = Some(loan.clone());
                    evidence.push_str(" and ");
                    evidence.push_str(extra);
                    durations.pop();
                }
            }
        }
        for (i, fact, evidence) in durations {
            answer(fact, 5, i, evidence)
        }
    }
}

impl Compiler<'_, '_> {
    // A reference copied from an immutable binding can be borrowed
    // again on a later row. A dot on the original lender can state
    // the end only if both the original loan and this reborrow end
    // at this exact cut. No function, coercion, raw pointer, field
    // assignment or possible reaching definition is transparent here.
    pub(super) fn alias_end(
        &self,
        p: &PlaceId,
        issue: Location,
        at: Location,
        to: Location,
    ) -> Option<EndLink> {
        let (_, Rvalue::Ref(_, BorrowKind::Shared, place)) = self.assignment(issue)? else {
            return None;
        };
        if place.projection[..] != [ProjectionElem::Deref] {
            return None;
        }
        let holder = self.named(Place::from(place.local))?;
        let mut local = place.local;
        let mut use_at = issue;
        let mut copies = Vec::new();
        for _ in 0..8 {
            let decl = &self.mir.local_decls[local];
            if decl.mutability.is_mut()
                || self.exposed.contains(&local)
                || !matches!(decl.ty.kind(),ty::Ref(_,_,m) if !m.is_mut())
            {
                return None;
            }
            let &[def] = self.definitions.get(&local)?.as_slice() else {
                return None;
            };
            if local.index() <= self.mir.arg_count || def == use_at || copies.contains(&def) {
                return None;
            }
            self.run(def, use_at)?;
            let (target, rv) = self.assignment(def)?;
            if target.as_local() != Some(local) {
                return None;
            }
            match rv {
                Rvalue::Use(Operand::Copy(prev)) => {
                    copies.push(def);
                    use_at = def;
                    local = prev.as_local()?;
                }
                Rvalue::Ref(_, BorrowKind::Shared, _) => {
                    let input = self.at_issue(def)?;
                    if input.index.is_none()
                        || !p.contains(&input.source.id)
                        || input.source.id.local == holder.id.local
                        || !self.ends(def, &input, at, to)
                        || !self.live_since(def, input.index, input.region, issue)
                    {
                        return None;
                    }
                    copies.reverse();
                    return Some(EndLink::Shared {
                        input,
                        holder,
                        copies,
                        issue,
                        prepared: None,
                    });
                }
                _ => return None,
            }
        }
        None
    }
}

impl Compiler<'_, '_> {
    // Two different issues through the very same alias can end at the
    // same cut. Distinguish them by the proved argument route, never
    // by their position in a list of statements.
    pub(super) fn alias_arguments(&self, requests: &[Request], proofs: &mut [Proven]) {
        let mut routes = BTreeMap::new();
        for p in proofs.iter() {
            let Fact::Relay {
                mode:
                    RelayMode::Reborrow {
                        source,
                        target: Some(_),
                        ..
                    },
                argument,
                receiver,
                ..
            } = &p.fact
            else {
                continue;
            };
            let Some(&origin) = p.route.first() else {
                continue;
            };
            let arg = PreparedArgument {
                callee: receiver.clone(),
                argument: *argument,
                route: p.route.clone(),
            };
            let entry = routes
                .entry(origin)
                .or_insert(Some((source.id.clone(), arg)));
            if entry.as_ref().is_some_and(|(from, to)| {
                *from != source.id || to.route != p.route || to.argument != *argument
            }) {
                *entry = None;
            }
        }
        for p in proofs.iter_mut() {
            let Fact::End {
                loan,
                link:
                    Some(EndLink::Shared {
                        issue, prepared, ..
                    }),
                ..
            } = &mut p.fact
            else {
                continue;
            };
            let Some(Some((source, arg))) = routes.get(issue) else {
                continue;
            };
            let MarkWitness::Edge(end, _) = p.domain.witness else {
                continue;
            };
            let Some(&call) = arg.route.last() else {
                continue;
            };
            if loan.receiver.is_none()
                && loan.source.id == *source
                && self.run(call, end).is_some()
                && self.live_since(*issue, loan.index, loan.region, call)
            {
                *prepared = Some(arg.clone());
            }
        }
        self.secondary_ends(requests, proofs, &routes);
    }
}

type ArgumentRoutes = BTreeMap<Location, Option<(PlaceId, PreparedArgument)>>;
impl Compiler<'_, '_> {
    // A fresh shared reference can immediately be borrowed again
    // through its unnamed destination. Treat the ends as a pair
    // only on a dot that retained both exact outgoing occurrences.
    fn secondary_ends(&self, requests: &[Request], proofs: &mut [Proven], routes: &ArgumentRoutes) {
        let mut edges = BTreeMap::<_, Vec<_>>::new();
        for r in requests {
            if let (Question::Change(p, Some(k), _), MarkWitness::Edge(a, b)) =
                (&r.question, &r.domain.witness)
            {
                edges.entry((r.node, *a, *b)).or_default().push((p, *k, r));
            }
        }
        for p in proofs {
            let Fact::End {
                loan,
                link,
                secondary,
                possible: None,
                purpose: None,
                guard_end: None,
                ..
            } = &mut p.fact
            else {
                continue;
            };
            if loan.kind != LoanKind::Shared
                || loan.receiver.is_some()
                || p.both.is_some()
                || p.contrast.is_some()
                || p.capture.is_some()
                || p.approach.is_some()
                || !matches!(
                    link,
                    None | Some(EndLink::Shared {
                        prepared: Some(_),
                        ..
                    })
                )
            {
                continue;
            }
            let MarkWitness::Edge(at, to) = p.domain.witness else {
                continue;
            };
            let Some(items) = edges.get(&(p.node, at, to)) else {
                continue;
            };
            if items.len() < 2 {
                continue;
            }
            let Some(&(id, first, _)) = items.iter().find(|(_, k, _)| k.slot == p.order.2) else {
                continue;
            };
            let Some(issue) = first.issue else { continue };
            if format!("{issue:?}") != loan.issue {
                continue;
            }
            let Some((tmp, Rvalue::Ref(_, BorrowKind::Shared, _))) = self.assignment(issue) else {
                continue;
            };
            let Some((read, via, true)) = self.projected_use(*tmp, issue) else {
                continue;
            };
            let Some(&(_, k, r)) = items
                .iter()
                .find(|(q, k, _)| *q == id && k.issue == Some(read) && k.slot != first.slot)
            else {
                continue;
            };
            if self.at_issue(read).is_some() || self.home(r).is_none() {
                continue;
            }
            let Some((_, Rvalue::Ref(region, BorrowKind::Shared, _))) = self.assignment(read)
            else {
                continue;
            };
            let ty::ReVar(vid) = region.kind() else {
                continue;
            };
            let region = vid.as_u32();
            let Some(site) = self.second_site(read, region) else {
                continue;
            };
            if site.index.is_some_and(|i| i != k.slot)
                || !self.live_since(read, site.index, region, at)
                || !self
                    .raw
                    .regions
                    .get(&region)
                    .is_some_and(|s| s.contains(&loc(read)) && !s.contains(&loc(to)))
                || !self.live_since(issue, loan.index, loan.region, read)
            {
                continue;
            }
            let prepared = routes
                .get(&issue)
                .and_then(|v| v.as_ref())
                .and_then(|(source, arg)| {
                    let call = *arg.route.last()?;
                    (source == &loan.source.id
                        && arg.route.get(1) == Some(&read)
                        && self.run(call, at).is_some()
                        && self.live_since(read, site.index, region, call))
                    .then(|| arg.clone())
                });
            if link.is_some() && prepared.is_none() {
                continue;
            }
            *secondary = Some(SecondaryEnd {
                site,
                slot: k.slot,
                region,
                via,
                prepared,
            });
            p.evidence.push_str(&format!(
                "; reborrow at {read:?} region '?{region} exits on {at:?} -> {to:?}"
            ));
        }
    }
}
