//! Read one generated tuple field. Its address may borrow a slot,
//! lend a temporary result or forward an existing element address.
use super::*;
use crate::steps::formatting::instructions::Address;

pub(super) struct AddressProof<'a, 'tcx> {
    pub tcx: TyCtxt<'tcx>,
    pub slots: &'a Storage,
    pub proof: &'a mut Proof,
    pub issues: &'a BTreeSet<(usize, usize, usize)>,
    pub until: usize,
    pub hidden: &'a mut BTreeSet<usize>,
}

impl<'tcx> Walk<'_, 'tcx> {
    pub(super) fn format_field(
        &mut self,
        h: &mut History,
        input: &Address,
        k: Id,
        address: AddressProof<'_, 'tcx>,
    ) -> Check<()> {
        let AddressProof {
            tcx,
            slots,
            proof,
            issues,
            until,
            hidden,
        } = address;
        let b = &self.facts.body;
        let call = proof.call;
        let at = slots.definitions[&input.local];
        let start = slots.steps[&at];
        let events = self.events(start);
        let temporary = self.formats.temporaries.get(&input.source);
        if let Some(value) = self.formats.promotions.get(&input.source) {
            let load = slots.definitions[&input.source];
            let Some(S::Assign(assignment)) = b[load.block]
                .statements
                .get(load.statement_index)
                .map(|s| &s.kind)
            else {
                return Err(bad(start, "promoted load"));
            };
            let Rvalue::Use(Operand::Constant(c)) = &assignment.1 else {
                return Err(bad(start, "promoted constant"));
            };
            if load != value.load
                || at != value.address
                || slots.steps[&load] >= start
                || events.len() != if value.folded() { 1 } else { value.steps.len() }
                || events.end != k + 1
                || self.facts.borrow_set.location_map().contains_key(&at)
                || !matches!(h.events[k].action, Compute{site,..} if site == input.token)
            {
                return Err(bad(start, "promoted input"));
            }
            let mut regions = vec![];
            tcx.for_each_free_region(&c.const_.ty(), |r| regions.push(vid(r)));
            let from = regions.into_iter().collect::<Check<Vec<_>>>()?;
            let Compute { ref result, .. } = h.events[k].action else {
                return Err(bad(start, "no constant input"));
            };
            if from.len() != 1 + result.inner_lifetimes().len() + usize::from(result.is_reference())
            {
                return Err(bad(start, "promoted address arity"));
            }
            slots.copy(proof, input.source, &from)?;
            return slots.copy(proof, input.local, slots.fields(input.source)?);
        }
        let mut needed = Vec::new();
        let mut from = Vec::new();
        let mut regions = Vec::new();
        tcx.for_each_free_region(&b.local_decls[input.source].ty, |r| regions.push(vid(r)));
        if temporary.is_some_and(|t| t.element()) {
            // &(*p) reborrows the element. In particular there
            // is no issue on p, the private receiver of Index.
            if !events.is_empty()
                || k >= events.start
                || self.facts.borrow_set.location_map().contains_key(&at)
                || !matches!(&h.events[k].action, Call {result, ..} if result.is_reference())
            {
                return Err(bad(start, "format reborrow"));
            }
        } else {
            let (index, outer, event) = self.reserve(h, start, issues)?;
            let by = event.map(|operand| Holder::Argument { operand, call });
            self.packed.push(Held {
                start,
                until,
                index,
                by,
            });
            from.push(outer);
            if let Some(t) = temporary {
                // The private address of a whole has a public
                // loan arrow. Its inner positions still have
                // to reach this field of the tuple.
                let expected = if t.whole() {
                    events == (k..k + 1)
                        && matches!(h.events[k].action, Lend{value,..} if value < k && self.points[value] <= start)
                } else {
                    events.is_empty() && k < events.start
                };
                let witnesses = if t.whole() {
                    &mut proof.temporaries
                } else {
                    &mut proof.scalars
                };
                if event.is_some()
                    || !expected
                    || !hidden.insert(index)
                    || witnesses
                        .insert(
                            k,
                            Witness {
                                index,
                                reserve: position(at),
                                owner: None,
                            },
                        )
                        .is_some()
                {
                    return Err(bad(start, "format temporary issue"));
                }
            } else {
                if event != Some(k) || !events.contains(&k) {
                    return Err(bad(start, "format issue"));
                }
                self.last_operand.record(call, k, &[index]);
                needed.push(k);
            }
        }
        // The private loan belongs to the stored value. The address
        // inside it still has the carrier of the selected input.
        let supplied = Input::From(k);
        let supplier = match *supplied.address(&h.events) {
            Input::From(p) => Some(p),
            Input::Constant => None,
            _ => return Err(bad(start, "not an address")),
        };
        let content = from.len();
        from.extend(regions.into_iter().collect::<Check<Vec<_>>>()?);
        if b.local_decls[input.source].ty.is_ref() {
            let c = self
                .carriers
                .at(input.source, start)
                .ok_or(bad(start, "format source"))?;
            // A named pointer lends its slot as well as its contents.
            // A returned pointer lends a private slot. Its contents
            // come from the same call as on an ordinary delivery.
            let received = if temporary.is_none() {
                c.receipt == Some(h.shared.loans[&k].receipt)
            } else {
                c.receipt.is_none()
                    && c.operand == supplier
                    && (supplier.is_some() || c.origin == Some(Origin::Literal))
            };
            if !received {
                return Err(bad(start, "format receipt"));
            }
            if from.get(content) != Some(&c.region) {
                return Err(bad(start, "format reference region"));
            }
            needed.extend(c.issues(&h.shared.results));
            if let (Some(k), Some(all)) = (supplier, self.origins.get(&input.source)) {
                let selected;
                let origins = if temporary.is_none() {
                    all
                } else {
                    selected = self.selected_origins(h, k, c, all);
                    &selected
                };
                let by = Some(Holder::Argument { operand: k, call });
                self.packed.extend(origins.iter().map(|&index| Held {
                    start,
                    until,
                    index,
                    by,
                }));
                self.last_operand.record(call, k, origins);
            }
        }
        slots.copy(proof, input.local, &from)?;
        if needed.is_empty() {
            return Ok(());
        }
        let k = supplier.ok_or(bad(start, "literal needs a loan"))?;
        if h.shared
            .arguments
            .insert(
                k,
                Waiting {
                    call,
                    issues: needed,
                },
            )
            .is_some()
        {
            return Err(bad(start, "duplicate format input"));
        }
        self.evidence.arguments.insert(k, input.local.index());
        Ok(())
    }
}
