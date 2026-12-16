//! A comparison and the failure report are separate calls. In
//! particular, the second argument of the panic helper is its first
//! displayed operand. No equality between those ABI slots is assumed.
use super::*;

struct Input {
    mac: String,
    purpose: MacroUse,
    arg: usize,
    passed: PlaceId,
    route: Vec<Location>,
    failure: Option<(Location, Location)>,
}
impl<'tcx> Compiler<'_, 'tcx> {
    fn failure_input(&self, issue: Location, loan: &Loan, usage: &BorrowUse) -> Option<Input> {
        let &BorrowUse::Assertion {
            mac,
            operand,
            packed,
            unpacked,
            comparison,
            ..
        } = usage
        else {
            return None;
        };
        let (holder, _) = self.assignment(unpacked)?;
        let mut test = comparison;
        for _ in 0..12 {
            if matches!(self.term(test), Some(TerminatorKind::SwitchInt { .. })) {
                break;
            }
            let &[next] = self.next.get(&test)?.as_slice() else {
                return None;
            };
            if self.prev.get(&next)?.as_slice() != [test] {
                return None;
            }
            test = next
        }
        let TerminatorKind::SwitchInt { .. } = self.term(test)? else {
            return None;
        };
        let targets = self.next.get(&test)?;
        let (leg, call) = targets
            .iter()
            .find_map(|leg| {
                let other = targets.iter().find(|&to| to != leg)?;
                let Cue::AssertSuccess { mac: other_mac, .. } =
                    self.assertion_success(test, *other)?
                else {
                    return None;
                };
                (mac == other_mac).then_some((leg, self.mir.terminator_loc(leg.block)))
            })
            .map(|(l, b)| (*l, b))?;
        if self.branch(call) != Some((test, leg))
            || !self.live_since(issue, loan.index, loan.region, call)
        {
            return None;
        }
        let TerminatorKind::Call {
            args, target: None, ..
        } = self.term(call)?
        else {
            return None;
        };
        let arg = operand + 1;
        let passed = args.get(arg)?.node.place()?;
        let mut slot = passed;
        let mut cursor = call;
        let mut route = vec![call];
        for _ in 0..2 {
            let &[at] = self.definitions.get(&slot.as_local()?)?.as_slice() else {
                return None;
            };
            let (dest, Rvalue::Ref(_, BorrowKind::Shared, q)) = self.assignment(at)? else {
                return None;
            };
            if *dest != slot
                || q.projection[..] != [ProjectionElem::Deref]
                || (if cursor == call {
                    self.consumer(at, *dest) != Some(cursor)
                } else {
                    self.straight(at, cursor) != Some(1) || self.exposed.contains(&slot.local)
                })
                || self.run(leg, at).is_none()
            {
                return None;
            }
            route.push(at);
            cursor = at;
            slot = Place::from(q.local)
        }
        if *holder != slot {
            return None;
        }
        route.extend([unpacked, packed, issue]);
        route.reverse();
        Some(Input {
            mac: mac.into(),
            purpose: MacroUse::Failure,
            arg,
            passed: PlaceId::new(self.tcx, passed),
            route,
            failure: Some((test, leg)),
        })
    }

    pub(super) fn macro_inputs(
        &self,
        requests: &[Request],
        out: &mut Vec<Proven>,
        nodes: &[roxmltree::Node<'_, '_>],
    ) {
        let mut calls = BTreeMap::new();
        let mut used = BTreeSet::new();
        let mut work = vec![];
        for p in out.iter() {
            if p.capture.is_some() {
                continue;
            }
            if let (
                Fact::Borrow {
                    loan,
                    usage: Some(BorrowUse::Assertion { .. }),
                    ..
                },
                MarkWitness::Point(Cut::At(at)),
            ) = (&p.fact, &p.domain.witness)
            {
                if used.insert(*at) {
                    work.push((*at, loan.clone(), None, p.node, p.domain.clone(), p.order));
                }
            }
            if let Fact::Result {
                via: ResultPath::ForFormatting { .. },
                ..
            } = &p.fact
            {
                if let MarkWitness::Edge(call, _) = p.domain.witness {
                    used.insert(call);
                }
            }
            let rank = match nodes[p.node].attribute("data-rv-kind") {
                Some("fn") => 0,
                Some("call") => 1,
                Some("arrow") => 2,
                Some("dot") if matches!(p.fact, Fact::Activate { .. } | Fact::End { .. }) => 3,
                _ => continue,
            };
            for at in p.route.iter().copied().chain(match p.domain.witness {
                MarkWitness::Edge(a, _) => Some(a),
                _ => None,
            }) {
                if !matches!(self.term(at), Some(TerminatorKind::Call { .. })) {
                    continue;
                }
                if calls.get(&at).is_none_or(|(r, _, _, _)| *r > rank) {
                    calls.insert(at, (rank, p.node, p.domain.clone(), p.order));
                }
            }
        }
        for r in requests {
            if let (Question::CallBoundary, MarkRef::Operand(at)) = (&r.question, r.domain.mark) {
                if self.reachable.contains(&at) {
                    calls
                        .entry(at)
                        .or_insert((0, r.node, r.domain.clone(), (0, 0, 0)));
                }
            }
        }
        for (call, (_, node, domain, order)) in calls {
            if used.contains(&call) {
                continue;
            }
            let Some(TerminatorKind::Call { destination, .. }) = self.term(call) else {
                continue;
            };
            let Some((dest, name, normal)) = self.temporary_result(call, destination.local) else {
                continue;
            };
            if !self.real_edge(call, normal) {
                continue;
            }
            let Some((issue, loan)) = self.lent_result(normal, &dest) else {
                continue;
            };
            if self.run(call, issue).is_none() || !used.insert(issue) {
                continue;
            }
            work.push((issue, loan, Some(name), node, domain, order))
        }
        for (issue, loan, producer, node, domain, order) in work {
            let mut inputs = vec![];
            if let Some(
                a @ BorrowUse::Assertion {
                    mac,
                    operand,
                    packed,
                    unpacked,
                    read,
                    comparison,
                    reborrow,
                    ..
                },
            ) = self.assertion(issue, &loan)
            {
                if let Some(BorrowUse::Assertion { passed, .. }) = reborrow.then_some(&a) {
                    inputs.push(Input {
                        mac: mac.into(),
                        purpose: MacroUse::Comparison,
                        arg: operand,
                        passed: passed.clone(),
                        route: vec![issue, packed, unpacked, read, comparison],
                        failure: None,
                    });
                }
                if producer.is_none() {
                    if let Some(input) = self.failure_input(issue, &loan, &a) {
                        inputs.push(input)
                    }
                }
            } else if let Some(f) = self.formatting(issue, &loan) {
                inputs.push(Input {
                    mac: f.mac,
                    purpose: MacroUse::Formatting,
                    arg: 0,
                    passed: f.passed,
                    route: vec![issue, f.packed, f.reborrow, f.builder],
                    failure: None,
                });
            }
            for x in inputs {
                let at = *x.route.last().unwrap();
                let mut d = domain.clone();
                d.witness = MarkWitness::Point(Cut::At(at));
                let arm = x.failure.or_else(|| self.branch(at));
                let cue = if x.failure.is_some() {
                    Some(Cue::AssertFailure { mac: x.mac.clone() })
                } else {
                    arm.and_then(|(a, b)| self.cue(a, b))
                };
                let evidence = x
                    .route
                    .iter()
                    .map(|&at| format!("{at:?} {}", self.raw.mir.steps[&loc(at)].stmt))
                    .collect::<Vec<_>>()
                    .join(" → ");
                let fact = Fact::MacroInput {
                    mac: x.mac,
                    purpose: x.purpose,
                    loan: loan.clone(),
                    producer: producer.clone(),
                    arg: x.arg,
                    passed: x.passed,
                };
                let phase = order.1 + 1 + usize::from(x.failure.is_some());
                out.push(Proven {
                    node,
                    domain: d,
                    order: (order.0, phase, x.arg),
                    fact,
                    arm,
                    cue,
                    context: vec![Cut::At(issue), Cut::At(at)],
                    evidence,
                    route: x.route,
                    last_read: None,
                    contrast: None,
                    approach: None,
                    both: None,
                    departure: None,
                    capture: None,
                });
            }
        }
    }
}
