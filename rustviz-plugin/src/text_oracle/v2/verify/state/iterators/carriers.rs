//! An origin containing a loan is not proof of a pointer's contents.
//! Qualify the existing use-liveness proof when a field can be replaced
//! or a call signature ties more than one input to its result.
use super::*;

#[derive(Default)]
pub(in crate::text_oracle::v2) struct TrackedHolder {
    pub signature: bool,
    pub field: Option<Named>,
}

impl<'tcx> State<'_, 'tcx> {
    pub(super) fn track_holders(
        &mut self,
        c: &Compiler<'_, 'tcx>,
        proofs: &mut [Proven],
        nodes: &[roxmltree::Node<'_, '_>],
    ) {
        if !proofs.iter().any(|p| {
            !p.execution.carriers.is_empty()
                || matches!(
                    p.fact(),
                    Fact::Access {
                        access: Access::ExclusiveLoan,
                        holder: Some(_),
                        ..
                    }
                )
        }) {
            return;
        }
        // One Signature proof can cover two inputs. A coercion or
        // another parameter can also leave one proof per input. Each
        // proof compares formal regions with the single outer return
        // lifetime. Never unite input lifetimes by comparing actuals.
        let mut tied = BTreeMap::<_, BTreeSet<_>>::new();
        for p in proofs.iter() {
            let Fact::Signature {
                call,
                dest,
                argument,
                second,
                ..
            } = p.fact()
            else {
                continue;
            };
            if !dest.id.projection.is_empty() {
                continue;
            }
            let Some(TerminatorKind::Call {
                destination, args, ..
            }) = c.term(*call)
            else {
                continue;
            };
            if args.len() < 2
                || destination.as_local() != Some(dest.id.local)
                || !destination.ty(c.mir, c.tcx).ty.is_ref()
            {
                continue;
            }
            let inputs = tied.entry((*call, dest.id.local)).or_default();
            inputs.insert(*argument);
            if second.is_some() {
                inputs.insert(2);
            }
        }
        tied.retain(|_, inputs| inputs.len() >= 2);
        let (Some(input), Some(table)) = (&c.bwf.input_facts, &c.bwf.location_table) else {
            return;
        };
        let holders: BTreeSet<_> = proofs
            .iter()
            .flat_map(|p| p.execution.carriers.iter().map(|(h, _)| h.id.local))
            .collect();
        if holders.is_empty() && tied.is_empty() {
            return;
        }
        // The call can return a variant without the reference (e.g.
        // None). The live origin proves the restriction independently
        // of which variant is returned. Never predict a variant here.
        let alternatives: BTreeSet<_> = holders
            .iter()
            .copied()
            .filter(|&h| {
                let ty::Adt(adt, _) = c.mir.local_decls[h].ty.kind() else {
                    return false;
                };
                let Some(&[def]) = c.definitions.get(&h).map(Vec::as_slice) else {
                    return false;
                };
                adt.is_enum()
                    && adt.variants().len() > 1
                    && matches!(c.term(def), Some(TerminatorKind::Call {
                        destination, target: Some(_), ..
                    }) if destination.as_local() == Some(h))
            })
            .collect();
        let mut writes = BTreeMap::<_, Vec<_>>::new();
        let mut indirect = BTreeMap::new();
        for &at in &c.reachable {
            if c.mir[at.block].is_cleanup {
                continue;
            }
            // Replacing a nested tuple or struct can change a reference
            // just like writing the reference field itself. Even a call
            // result can move from a temporary into this field.
            let Some((dst, _)) = c.assignment(at) else {
                continue;
            };
            if dst.projection.is_empty()
                || !dst
                    .ty(c.mir, c.tcx)
                    .ty
                    .walk()
                    .any(|arg| arg.as_region().is_some())
            {
                continue;
            }
            let fields =
                |qs: &[PlaceElem<'tcx>]| qs.iter().all(|q| matches!(q, ProjectionElem::Field(..)));
            if fields(dst.projection) && holders.contains(&dst.local) {
                writes.entry(dst.local).or_default().push((at, *dst));
                continue;
            }
            // An item of IterMut can be used to replace a reference in
            // the container. Look only in the OUTER origin of the slot.
            // The inner lifetime can carry the old lender instead. This
            // selects the loan wording, never a claim about the index,
            // which referent changed, or which branch made the write.
            let [ProjectionElem::Deref, rest @ ..] = &dst.projection[..] else {
                continue;
            };
            let ty::Ref(r, _, m) = c.mir.local_decls[dst.local].ty.kind() else {
                continue;
            };
            let ty::ReVar(origin) = r.kind() else {
                continue;
            };
            if holders.is_empty() || !m.is_mut() || !fields(rest) {
                continue;
            }
            let pol = crate::portable::full_polonius(c.mir.source.def_id(), input);
            let Some(tokens) = pol
                .origin_contains_loan_at
                .get(&table.start_index(at))
                .and_then(|s| s.get(&origin.into()))
            else {
                continue;
            };
            for token in tokens {
                let k = token.index();
                let Some((&issue, bd)) = c.bwf.borrow_set.location_map().get_index(k) else {
                    continue;
                };
                let Some(h) = bd.borrowed_place().as_local() else {
                    continue;
                };
                if matches!(bd.kind(), BorrowKind::Mut { .. })
                    && holders.contains(&h)
                    && issue.dominates(at, c.mir.basic_blocks.dominators())
                    && self.in_scope(k, at, false)
                    && c.continuous(k, at)
                {
                    indirect.entry(h).or_insert((at, dst.local, k, issue));
                }
            }
        }
        if tied.is_empty() && alternatives.is_empty() && writes.is_empty() && indirect.is_empty() {
            return;
        }
        for p in proofs {
            let Fact::Access {
                access: access @ (Access::SharedLoan | Access::ExclusiveLoan),
                holder,
                place,
                ..
            } = p.fact()
            else {
                continue;
            };
            if p.execution.capture_loan.is_some() {
                continue;
            }
            // The existing downgrade clause already says the shared
            // reference keeps the mutable borrow active. Retain that
            // distinction between the two permissions.
            if matches!(access, Access::ExclusiveLoan)
                && p.execution
                    .carriers
                    .iter()
                    .any(|(h, _)| h.ty == Category::SharedRef)
            {
                continue;
            }
            // A lone mutable reference can already be the interval's
            // holder. It has the checked loan in its outer origin at
            // every sample, but the signature still need not select
            // this lender. Use the direct holder only for an exact loan.
            let mut proof = TrackedHolder::default();
            if p.execution.carriers.is_empty() {
                let Some(holder) = holder else { continue };
                let h = holder.id.local;
                let Some(&[def]) = c.definitions.get(&h).map(Vec::as_slice) else {
                    continue;
                };
                if !matches!(access, Access::ExclusiveLoan)
                    || !holder.id.projection.is_empty()
                    || !p
                        .execution
                        .exclusive
                        .as_ref()
                        .is_some_and(|q| q.id == place.id)
                    || !tied.contains_key(&(def, h))
                {
                    continue;
                }
                proof.signature = true;
            }
            let mut qualify = false;
            for (holder, k) in &p.execution.carriers {
                let h = holder.id.local;
                let Some(&[def]) = c.definitions.get(&h).map(Vec::as_slice) else {
                    continue;
                };
                if let Some(inputs) = tied.get(&(def, h)) {
                    qualify = true;
                    proof.signature = p.execution.carriers.len() == 1;
                    p.evidence.push_str(&format!(
                        "; inputs {inputs:?} at {def:?} tied to the lifetime of {h:?}"
                    ));
                }
                if alternatives.contains(&h) {
                    qualify = true;
                    p.evidence.push_str(&format!(
                        "; {h:?} returned at {def:?} has multiple variants, no variant inferred"
                    ));
                }
                if let Some(&(at, slot, loan, issue)) = indirect.get(&h) {
                    qualify = true;
                    p.evidence.push_str(&format!(
                        "; reference store at {at:?} through {slot:?}, outer origin contains mutable bw{loan} of {h:?} from {issue:?}"
                    ));
                }
                let Some(changes) = writes.get(&h) else {
                    continue;
                };
                qualify = true;
                if p.execution.carriers.len() != 1 {
                    continue;
                }
                // Only mention the write on the stroke that spans it and
                // when the *same* loan remains in a use-origin of this
                // holder on its normal successor.
                let node = nodes[p.node];
                let line = |key| node.attribute(key)?.parse::<usize>().ok();
                let (Some(lo), Some(hi)) = (line("data-rv-line"), line("data-rv-line-end")) else {
                    continue;
                };
                let Some((run, _)) = Self::sampling_points(c, &p.domain.witness) else {
                    continue;
                };
                for &(at, dst) in changes {
                    let span = c.mir.source_info(at).span;
                    if span.from_expansion()
                        || span.is_dummy()
                        || !def.dominates(at, c.mir.basic_blocks.dominators())
                    {
                        continue;
                    }
                    let Some(&(row, _)) = c.rows.get(&c.tcx.end_row_of(span).0) else {
                        continue;
                    };
                    let after = at.successor_within_block();
                    if !(lo..hi).contains(&row)
                        || !run.contains(&at)
                        || !run.contains(&after)
                        || !self.in_scope(*k, after, false)
                        || !c.continuous(*k, after)
                    {
                        continue;
                    }
                    let pol = crate::portable::full_polonius(c.mir.source.def_id(), input);
                    let Some(origins) = pol.origin_contains_loan_at.get(&table.start_index(after))
                    else {
                        continue;
                    };
                    let Some((_, origin)) = input.use_of_var_derefs_origin.iter().find(|(l, r)| {
                        *l == h
                            && origins
                                .get(r)
                                .is_some_and(|tokens| tokens.iter().any(|t| t.index() == *k))
                    }) else {
                        continue;
                    };
                    let Some(field) = c.named(dst) else { continue };
                    p.evidence.push_str(&format!("; bw{k} still in {origin:?} of {h:?} at {after:?} after writing {dst:?} at {at:?}"));
                    proof.field = Some(field);
                    break;
                }
            }
            if qualify || proof.signature {
                if proof.signature {
                    p.evidence
                        .push_str("; signature ties multiple inputs to the return lifetime");
                }
                p.execution.tracked_holder = Some(Box::new(proof));
            }
        }
    }
}
