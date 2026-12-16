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
                || self.raw.mir.exposed.contains_key(&l.as_u32())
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
        let sig = self
            .tcx
            .fn_sig(id)
            .instantiate_identity()
            .skip_norm_wip()
            .skip_binder();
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
                "{at:?} {id:?} {sig:?} argument {} = {actual:?}, second={second:?}",
                i + 1
            );
            answer(
                Fact::Signature {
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
