//! A macro can expand a single written argument into two checked
//! uses, one skipped by a constant test. The call-site span cannot
//! tell the two apart. Keep the conversion and drop at their own
//! witnesses and describe the transfer using the macro's name.
use super::*;

#[derive(Clone, Debug, Serialize)]
pub(in super::super) struct ExpandedTry {
    pub mac: String,
    pub function: String,
    #[serde(serialize_with = "location")]
    call: Location,
    #[serde(serialize_with = "location")]
    branch: Location,
    #[serde(serialize_with = "location")]
    exit: Location,
    pub skipped: Option<Bypass>,
}

#[derive(Clone, Debug, Serialize)]
pub(in super::super) struct Bypass {
    #[serde(serialize_with = "location")]
    assign: Location,
    #[serde(serialize_with = "location")]
    split: Location,
    #[serde(serialize_with = "location")]
    taken: Location,
    value: bool,
}

impl Compiler<'_, '_> {
    // This only refines the explanation of an existing event. Do
    // not remove the skipped edge from the borrow checker's graph.
    fn bypassed(&self, call: Location) -> Option<Bypass> {
        let (split, leg) = self.branch(call)?;
        let TerminatorKind::SwitchInt { discr, targets } = self.term(split)? else {
            return None;
        };
        let local = discr.place()?.as_local()?;
        let &[assign] = self.definitions.get(&local)?.as_slice() else {
            return None;
        };
        let (slot, Rvalue::Use(Operand::Constant(c))) = self.assignment(assign)? else {
            return None;
        };
        if !c.const_.ty().is_bool()
            || slot.as_local() != Some(local)
            || self.exposed.contains(&local)
            || assign.successor_within_block() != split
            || !self.real_edge(split, leg)
        {
            return None;
        }
        let bit = c.const_.try_to_scalar_int()?.to_bits_unchecked();
        let taken = targets.target_for_value(bit).start_location();
        (bit <= 1 && taken != leg && self.real_edge(split, taken)).then_some(Bypass {
            assign,
            split,
            taken,
            value: bit == 1,
        })
    }

    fn expanded_try(&self, exit: Location) -> Option<ExpandedTry> {
        let site = self.expansion_site(exit)?;
        let (
            Fact::Result {
                via:
                    ResultPath::EarlyReturn {
                        branch,
                        input,
                        family: "Option",
                        ..
                    },
                ..
            },
            _,
            _,
        ) = self.failure(exit)?
        else {
            return None;
        };
        let via = self.expansion_site(branch)?;
        if site.expansion != via.expansion
            || site.mac != via.mac
            || !self
                .mir
                .source_info(branch)
                .span
                .source_equal(self.mir.source_info(exit).span)
        {
            return None;
        }
        let TerminatorKind::Call { args, .. } = self.term(branch)? else {
            return None;
        };
        let [arg] = args.as_ref() else { return None };
        let (func, how, proof) = self.direct_result(branch, 0, &arg.node)?;
        let call = proof.call;
        let span = self.mir.source_info(call).span;
        if !matches!(how, Pass::ByValue)
            || proof.temporary != input
            || !self
                .mir
                .source_info(branch)
                .span
                .source_callsite()
                .contains(span)
            || self.invocation(call, func)
        {
            return None;
        }
        let function = self.interpolated_function(call, func.const_fn_def()?.0)?;
        let skipped = self.bypassed(call);
        if self.branch(call).is_some() && skipped.is_none() {
            return None;
        }
        Some(ExpandedTry {
            mac: site.mac,
            function,
            call,
            branch,
            exit,
            skipped,
        })
    }

    // In a repeated argument, distinguish the checked occurrence
    // from the one reached by the selected leg. A join along the
    // way is harmless. A further fork would need its own condition.
    fn paired_expansion(&self, skipped: &ExpandedTry, active: &ExpandedTry) -> bool {
        let Some(control) = &skipped.skipped else {
            return false;
        };
        if active.skipped.is_some()
            || skipped.mac != active.mac
            || skipped.function != active.function
            || !self
                .mir
                .source_info(skipped.call)
                .span
                .source_equal(self.mir.source_info(active.call).span)
            || !self
                .mir
                .source_info(skipped.branch)
                .span
                .source_callsite()
                .source_equal(self.mir.source_info(active.branch).span.source_callsite())
        {
            return false;
        }
        let mut at = control.taken;
        for _ in 0..self.next.len() {
            if at == active.call {
                return true;
            }
            let Some([next]) = self.next.get(&at).map(Vec::as_slice) else {
                return false;
            };
            if !self.real_edge(at, *next) {
                return false;
            }
            at = *next;
        }
        false
    }

    pub(super) fn expanded_questions(&self, proofs: &mut [Proven]) {
        let mut by_exit = BTreeMap::new();
        for p in proofs.iter() {
            if let (
                Fact::Result {
                    dest,
                    via: ResultPath::Whole,
                    ..
                },
                MarkWitness::Edge(exit, _),
            ) = (&p.fact, &p.domain.witness)
            {
                if dest.id.local == RETURN_PLACE
                    && dest.id.projection.is_empty()
                    && self.mir.source_info(*exit).span.from_expansion()
                {
                    if let Some(q) = self.expanded_try(*exit) {
                        by_exit.insert(*exit, q);
                    }
                }
            }
        }
        if by_exit.is_empty() {
            return;
        }
        let matched: BTreeSet<_> = by_exit
            .values()
            .filter(|a| {
                by_exit
                    .values()
                    .any(|b| self.paired_expansion(a, b) || self.paired_expansion(b, a))
            })
            .map(|q| q.exit)
            .collect();
        by_exit.retain(|key, _| matched.contains(key));
        if by_exit.is_empty() {
            return;
        }
        for p in proofs {
            if p.both.is_some()
                || p.contrast.is_some()
                || p.capture.is_some()
                || p.execution.poll.is_some()
            {
                continue;
            }
            let question = match (&p.fact, &p.domain.witness) {
                (
                    Fact::Result {
                        dest,
                        via: ResultPath::Whole,
                        ..
                    },
                    MarkWitness::Edge(at, _),
                ) if dest.id.local == RETURN_PLACE && dest.id.projection.is_empty() => {
                    by_exit.get(at)
                }
                (
                    Fact::Relay {
                        mode: RelayMode::Direct(Pass::ByValue),
                        argument: 1,
                        ..
                    },
                    MarkWitness::Edge(call, _),
                ) => by_exit
                    .values()
                    .find(|q| q.call == *call && p.route == [q.call, q.branch]),
                (
                    Fact::Drop {
                        decision: DropDecision::Direct,
                        scope_resource: Some(true),
                        temporary: false,
                        flag: false,
                        exit: Some((bb, i)),
                        leg: None,
                        ..
                    },
                    MarkWitness::Point(Cut::At(_)),
                ) => {
                    let exit = Location {
                        block: BasicBlock::from_u32(*bb),
                        statement_index: *i as usize,
                    };
                    by_exit
                        .get(&exit)
                        .filter(|_| p.departure == Some(exit) && p.route.first() == Some(&exit))
                }
                _ => None,
            };
            p.execution.expanded_try = question.cloned();
        }
    }
}
