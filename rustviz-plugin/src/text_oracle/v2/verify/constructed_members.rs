//! Recover the origin of a constructed value at an existing, verified
//! receipt or destruction. A scratch slot is identified by its reaching
//! definition. Sharing a line, type, spelling or destination is insufficient.
use super::*;

mod paths;
mod staging;
pub(in super::super) use paths::{Home, Input, Members, Product, Source};

#[derive(Debug)]
pub(in super::super) enum Detail {
    Members(Members),
    ClonePayload {
        source: String,
        payload: String,
        element: String,
        variant: String,
    },
    Input(Input),
    LoopInput {
        first: String,
        second: String,
    },
    ReferencedVariant {
        from: String,
        field: String,
        variant: String,
        callee: String,
    },
    ComparedTuple {
        operand: usize,
        callee: String,
        argument: usize,
        fields: [String; 2],
    },
    Discard {
        maker: String,
        payload: String,
        variant: String,
        owner: String,
    },
    Empty {
        from: String,
    },
    Single {
        from: String,
        array: String,
    },
    ReplacedVariant {
        from: String,
        variant: String,
        owner: String,
        dest: String,
    },
    ReplacedArray {
        first: String,
        second: String,
    },
    Prepared {
        question: String,
        parameter: String,
        callee: String,
    },
    Abandoned {
        from: String,
    },
}

impl<'tcx> Compiler<'_, 'tcx> {
    // Operand::Move alone also occurs for Copy types. Require borrowck's
    // actual MoveOut of that place at this point in addition to the type.
    fn moved_member(
        &self,
        md: &MoveData<'tcx>,
        at: Location,
        op: &Operand<'tcx>,
    ) -> Option<Place<'tcx>> {
        let Operand::Move(q) = op else { return None };
        (self.passing(op) == Some(Pass::Move)
            && md.loc_map[at]
                .iter()
                .any(|&i| md.move_paths[md.moves[i].path].place == *q))
        .then_some(*q)
    }

    fn prior_member(
        &self,
        md: &MoveData<'tcx>,
        at: Location,
        op: &Operand<'tcx>,
    ) -> Option<(Place<'tcx>, Location)> {
        let slot = self.moved_member(md, at, op)?;
        slot.as_local()?;
        let def = self.prior(slot, at)?;
        Some((slot, def))
    }

    fn temporary_drop(&self, p: &Proven) -> Option<(Location, Place<'tcx>)> {
        let Fact::Drop {
            decision:
                DropDecision::Direct
                | DropDecision::Runtime {
                    how: Lowering::Whole,
                    cleanup: None,
                    ..
                },
            place,
            temporary: true,
            flag: false,
            ..
        } = p.fact()
        else {
            return None;
        };
        let MarkWitness::Point(Cut::At(at)) = p.domain.witness else {
            return None;
        };
        let TerminatorKind::Drop { place: q, .. } = self.term(at)? else {
            return None;
        };
        (q.as_local().is_some()
            && PlaceId::new(self.tcx, *q) == place.id
            && !self.iterators.contains(&q.local)
            && self.reachable.contains(&at)
            && !self.mir[at.block].is_cleanup
            && !p.execution.empty_drop
            && p.execution.dispatch.is_none()
            && p.execution.overwrite.is_none())
        .then_some((at, *q))
    }

    // Rustc lowers an enum constructor to an assignment, not a call.
    // Do not attribute the drop to the call result that has moved out.
    fn discarded_variant(
        &self,
        md: &MoveData<'tcx>,
        drop: Location,
        slot: Place<'tcx>,
    ) -> Option<(Detail, String)> {
        let build = self.prior(slot, drop)?;
        let (out, Rvalue::Aggregate(kind, fields)) = self.assignment(build)? else {
            return None;
        };
        let Component::Variant {
            variant_name,
            arity: 1,
            ..
        } = self.component(kind, 0, fields.len())?
        else {
            return None;
        };
        let (input, call) = self.prior_member(md, build, fields.iter().next()?)?;
        let TerminatorKind::Call {
            destination,
            target: Some(normal),
            func,
            call_source: CallSource::Normal,
            ..
        } = self.term(call)?
        else {
            return None;
        };
        if *out != slot
            || *destination != input
            || self.mir.source_info(build).span.from_expansion()
            || self.mir.source_info(call).span.from_expansion()
            || !self.real_edge(call, normal.start_location())
            || self.consumer(call, input) != Some(build)
            || self.run(build, drop).is_none()
            || self.run(call, build).is_none()
        {
            return None;
        }
        Some((
            Detail::Discard {
                maker: self.result_name(call, func)?,
                payload: self.value_label(input)?,
                variant: variant_name,
                owner: self.value_label(slot)?,
            },
            format!(
                "{call:?} -> {normal:?}: {input:?}, {build:?} {slot:?} = {kind:?}(move \
                 {input:?}), retained drop at {drop:?}"
            ),
        ))
    }

    pub(super) fn constructed_members(&self, proofs: &mut [Proven], md: &MoveData<'tcx>) {
        // The arrow can already carry both the argument and the result.
        // Try the function label only when no such receipt fits at this
        // exact call. The order of marks is independent of MIR order.
        let mut receipts = BTreeSet::new();
        let mut labels = Vec::new();
        let mut temporaries = BTreeMap::new();
        let mut fallback = Vec::new();
        for (i, p) in proofs.iter_mut().enumerate() {
            if p.capture.is_some()
                || p.expansion.as_ref().is_some_and(|site| {
                    p.delivery() != Some(site.effect)
                        || !matches!(
                            p.fact(),
                            Fact::Store {
                                origin: Some(StoreOrigin::Element { vector: true, .. }),
                                ..
                            }
                        )
                })
                || p.execution.phrase.is_some()
                || p.execution.interval.is_some()
                || p.execution.poll.is_some()
                || p.execution.cleanup_only
                || p.execution.expanded_try.is_some()
                || p.execution.completion.is_some()
            {
                continue;
            }
            // A staged borrow may already fill its word budget with
            // the two distinct cut points. In that case also consider
            // the temporary's own proved creation on the same run.
            if let Fact::Store {
                dest,
                origin: Some(StoreOrigin::Aggregate { .. }),
                iterator: false,
                ..
            } = p.fact()
            {
                if let Some(at) = p.delivery() {
                    if let Some((out, Rvalue::Aggregate(..))) = self.assignment(at) {
                        if out.as_local().is_some()
                            && self.named(*out).is_none()
                            && dest.id == PlaceId::new(self.tcx, *out)
                            && matches!(p.domain.witness,MarkWitness::Point(Cut::At(k)) if k==at)
                        {
                            temporaries.insert(at, i);
                        }
                    }
                }
            }
            let detail = match p.fact() {
                Fact::Store { iterator: true, .. } => self.loop_members(md, p),
                Fact::Store {
                    origin: Some(StoreOrigin::Element { vector: true, .. }),
                    ..
                } => self.element_members(md, p),
                Fact::Store { .. } => self
                    .single_repeat(md, p)
                    .or_else(|| self.replacement_members(md, p))
                    .or_else(|| self.named_members(md, p)),
                Fact::WriteThrough { .. } => self.replacement_members(md, p),
                Fact::Drop {
                    temporary: true, ..
                } => self.temporary_drop(p).and_then(|(at, q)| {
                    self.discarded_variant(md, at, q)
                        .or_else(|| self.dropped_input(md, at, q))
                        .or_else(|| self.discarded_vector(md, at, q))
                }),
                Fact::Consumed { .. } => self.prepared_input(md, p),
                Fact::Borrow { .. } => self.borrowed_members(md, p),
                Fact::Handoff { delivery } => self.compared_tuple(p, delivery),
                Fact::Constructed { .. } | Fact::Relay { .. } | Fact::Result { .. } => self
                    .supplied_members(md, p)
                    .or_else(|| self.packed_input(md, p))
                    .or_else(|| self.referenced_variant(md, p)),
                Fact::Caption {
                    label: captions::Label::Function { .. },
                } => {
                    if let MarkWitness::Point(Cut::Before(at)) = p.domain.witness {
                        labels.push((i, at));
                    }
                    continue;
                }
                _ => None,
            };
            let Some((detail, evidence)) = detail else {
                continue;
            };
            let input = matches!(detail, Detail::Input(_));
            let tuple = matches!(
                &detail,
                Detail::Members(Members {
                    home: Home::TemporaryTuple,
                    ..
                })
            );
            let attached = attach(p, detail, evidence);
            if !attached && tuple {
                if let MarkWitness::Point(Cut::At(issue)) = p.domain.witness {
                    if let Some((_, Rvalue::Ref(_, _, place))) = self.assignment(issue) {
                        if let Some(build) = self.prior(Place::from(place.local), issue) {
                            fallback.push((build, i));
                        }
                    }
                }
            }
            if attached && input {
                if let MarkWitness::Edge(at, _) = p.domain.witness {
                    receipts.insert(at);
                }
            }
        }
        for (build, source) in fallback {
            let Some(&ix) = temporaries.get(&build) else {
                continue;
            };
            if let Some((detail, evidence)) = self.borrowed_members(md, &proofs[source]) {
                let target = &mut proofs[ix];
                if target.execution.construction.is_none() {
                    attach(target, detail, evidence);
                }
            }
        }
        for (i, at) in labels {
            if receipts.contains(&at) {
                continue;
            }
            let p = &mut proofs[i];
            if let Some((detail, evidence)) = self.packed_input(md, p) {
                if attach(p, detail, evidence) {
                    receipts.insert(at);
                }
            }
        }
    }
}

fn attach(p: &mut Proven, detail: Detail, evidence: String) -> bool {
    p.execution.construction = Some(Box::new(detail));
    // This refines an existing proof. Its original statement must
    // survive even where a long outer condition leaves no room.
    let (full, brief) = templates::render(p);
    if full.split_whitespace().count() > 25 || brief.split_whitespace().count() > 25 {
        p.execution.construction = None;
        return false;
    }
    p.evidence.push_str(" | constructed member ");
    p.evidence.push_str(&evidence);
    true
}
