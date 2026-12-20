//! An IndexMut input is not the mutable receiver of the next call.
//! A method on a field or through a stored reference has another
//! reservation, activated at that method's call and tracked separately.
use super::{project::Access, *};

impl Compiler<'_, '_> {
    fn projected_interval(&self, p: &Proven, existing: &[Proven]) -> Option<[Proven; 3]> {
        let &[issue, index] = p.route() else {
            return None;
        };
        let Fact::Borrow {
            loan: outer,
            to:
                Some(Destination::Call {
                    at,
                    argument: 1,
                    callee,
                    ..
                }),
            usage: None,
            formatting: None,
        } = p.fact()
        else {
            return None;
        };
        if outer.kind != LoanKind::Mutable
            || outer.receiver.is_some()
            || outer.via.is_some()
            || outer.reborrow_through.is_some()
            || outer.index != Some(*self.issues.get(&issue)?)
            || p.domain.witness != MarkWitness::Point(Cut::At(issue))
            || *at != format!("{index:?}")
            || p.expansion.is_some()
            || p.capture.is_some()
        {
            return None;
        }
        let TerminatorKind::Call {
            func,
            args,
            destination,
            ..
        } = self.term(index)?
        else {
            return None;
        };
        let [_, key] = args.as_ref() else { return None };
        let (_, Rvalue::Ref(_, _, base)) = self.assignment(issue)? else {
            return None;
        };
        let subscript = self.index_operand(&key.node, index)?;
        if self.named(*base)? != outer.source
            || self.callee(index, func)? != *callee
            || self.operator_expression(index)? != format!("{}[{subscript}]", outer.source.name)
        {
            return None;
        }
        let (reserve, q, true) = self.projected_operand(*destination, index)? else {
            return None;
        };
        if !self.selected_member(q) || self.mir[reserve.block].is_cleanup {
            return None;
        }
        let (
            slot,
            Rvalue::Ref(
                _,
                BorrowKind::Mut {
                    kind: MutBorrowKind::TwoPhaseBorrow,
                },
                _,
            ),
        ) = self.assignment(reserve)?
        else {
            return None;
        };
        self.run(issue, reserve)?;
        let target = self.indexed_target(q, reserve, Access::Receiver)?;
        let mut loan = self.at_issue(reserve)?;
        let k = loan.index?;
        let (&start, bd) = self.bwf.borrow_set.location_map().get_index(k)?;
        let TwoPhaseActivation::ActivatedAt(call) = bd.activation_location() else {
            return None;
        };
        if target.route != [issue, index]
            || target.dest.id != loan.source.id
            || start != reserve
            || bd.borrowed_place() != q
            || bd.assigned_place() != *slot
            || loan.kind != LoanKind::Mutable
            || loan.receiver.is_some()
            || call.block != reserve.block
            || !self.reachable.contains(&call)
            || existing.iter().any(|proof| {
                matches!(proof.fact(),
                Fact::Reserve{loan,..} | Fact::Activate{loan,..} | Fact::End{loan,..}
                if loan.index == Some(k))
            })
        {
            return None;
        }
        let TerminatorKind::Call {
            args,
            target: Some(next),
            call_source: CallSource::Normal,
            ..
        } = self.term(call)?
        else {
            return None;
        };
        let method = self.activation_method(reserve, call)?;
        let after = next.start_location();
        // A stored receiver may survive an intervening evaluation.
        // Restrict this explanation to a direct use, and never infer
        // a loan exit merely because the method returns.
        if args
            .iter()
            .skip(1)
            .any(|arg| !matches!(arg.node, Operand::Constant(_)))
            || !self.mir[call.block]
                .statements
                .get(reserve.statement_index + 1..call.statement_index)?
                .iter()
                .all(|s| matches!(s.kind, StatementKind::StorageDead(_) | StatementKind::Nop))
            || !self.real_edge(call, after)
            || !self.ends(issue, outer, call, after)
            || !self.ends(reserve, &loan, call, after)
        {
            return None;
        }
        loan.source = target.dest;
        let end = CallEnd::Named(method.method.clone());
        let route = [issue, index, reserve, call];
        let evidence = route
            .iter()
            .map(|&step| {
                Some(format!(
                    "{step:?} {}",
                    self.raw.mir.steps.get(&loc(step))?.stmt
                ))
            })
            .collect::<Option<Vec<_>>>()?
            .join(" → ");
        let evidence = format!(
            "{evidence}; bw{k} ActivatedAt({call:?}), region '?{} exits on {call:?} -> {after:?}",
            loan.region
        );
        let prove = |phase, fact| {
            let mut domain = p.domain.clone();
            let site = if phase == 1 { reserve } else { call };
            let arm = self.branch(site);
            // The same arrow carries the operator and the method
            // it supplies. Each clause has its own MIR witness.
            domain.witness = if phase == 1 {
                MarkWitness::Point(Cut::At(reserve))
            } else {
                MarkWitness::Edge(call, after)
            };
            Proven {
                execution: Default::default(),
                node: p.node,
                domain,
                fact,
                evidence: evidence.clone(),
                order: (p.order.0, phase, k),
                arm,
                cue: arm.and_then(|(x, y)| self.cue(x, y)),
                route: if phase == 1 {
                    route[..3].to_vec()
                } else {
                    route.to_vec()
                },
                context: if phase == 1 {
                    vec![Cut::At(reserve)]
                } else {
                    vec![Cut::At(reserve), Cut::OnEdge(call, after)]
                },
                both: None,
                expansion: None,
                capture: None,
                departure: None,
                last_read: None,
                approach: None,
                contrast: None,
            }
        };
        Some([
            prove(
                1,
                Fact::Reserve {
                    loan: loan.clone(),
                    aggregate: None,
                    slice_coercion: false,
                },
            ),
            prove(
                2,
                Fact::Activate {
                    loan: loan.clone(),
                    method: Some(method),
                    site: ActivationSite::Call,
                },
            ),
            prove(
                5,
                Fact::End {
                    loan,
                    secondary: None,
                    operand: None,
                    returning: Some(end),
                    link: None,
                    possible: None,
                    purpose: None,
                    guard_end: None,
                },
            ),
        ])
    }

    pub(in super::super) fn indexed_calls(&self, out: &mut Vec<Proven>) {
        for i in 0..out.len() {
            if let Some(steps) = self.projected_interval(&out[i], out) {
                out.extend(steps);
            }
        }
    }
}
