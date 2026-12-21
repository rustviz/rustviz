//! A failed comparison can lead to another comparison of exactly
//! the same scrutinee. Use the two distinct argument receipts and
//! both edges of the same loan. Rendering "the comparison" on the
//! second edge would identify neither the decision nor the return.
use super::*;

#[derive(Clone, Serialize)]
pub(in super::super) struct Pair {
    #[serde(serialize_with = "location")]
    first: Location,
    #[serde(serialize_with = "location")]
    next: Location,
    pub test: String,
    pub retry: String,
    pub guard: Option<String>,
    pub on_return: bool,
    pub combined: bool,
}

fn test(p: &Proven) -> Option<(Location, Location, Location, &PlaceId, &str)> {
    let Fact::Relay {
        mode:
            RelayMode::Tested {
                literal,
                selected,
                consumer,
            },
        argument: 1,
        ..
    } = p.fact()
    else {
        return None;
    };
    let &[source, start, call] = p.route() else {
        return None;
    };
    (consumer == &format!("{call:?}")).then_some((source, start, call, selected, literal))
}

fn end(p: &Proven) -> Option<&Loan> {
    let Fact::End {
        loan,
        secondary: None,
        operand: None,
        link: None,
        possible: None,
        purpose: None,
        guard_end: None,
        ..
    } = p.fact()
    else {
        return None;
    };
    (loan.via.is_none()
        && (loan.index.is_some()
            || (loan.kind == LoanKind::Shared && loan.reborrow_through.is_some()))
        && p.departure.is_none()
        && p.approach.is_none()
        && p.both.is_none()
        && p.execution.end_origin.is_none()
        && p.execution.message.is_none())
    .then_some(loan)
}

/// The result produced by a particular eq, including both outcomes.
/// Do not infer this from a label or a shared drawing coordinate.
#[derive(Clone, Copy)]
pub(super) struct Outcomes {
    pub(super) split: Location,
    pub(super) yes: Location,
    pub(super) no: Location,
}

impl Compiler<'_, '_> {
    pub(super) fn tested_outcomes(&self, call: Location) -> Option<Outcomes> {
        let TerminatorKind::Call {
            destination,
            target: Some(block),
            ..
        } = self.term(call)?
        else {
            return None;
        };
        let split = block.start_location();
        if !self.real_edge(call, split)
            || self.prev.get(&split)?.as_slice() != [call]
            || destination.as_local().is_none()
            || !destination.ty(self.mir, self.tcx).ty.is_bool()
        {
            return None;
        }
        let TerminatorKind::SwitchInt { discr, targets } = self.term(split)? else {
            return None;
        };
        let yes = targets.target_for_value(1).start_location();
        let no = targets.target_for_value(0).start_location();
        (discr.place()? == *destination
            && yes != no
            && self.real_edge(split, yes)
            && self.real_edge(split, no)
            && self.next.get(&split)?.len() == 2)
            .then_some(Outcomes { split, yes, no })
    }

    /// BorrowSet can omit the shared reborrow of the receiver. In
    /// that case use precisely the Ref which supplied this method.
    /// A recorded parent can itself end on these two edges. Report
    /// that loan on its own lender, without inferring an alias here.
    fn tested_region(
        &self,
        loan: &Loan,
        source: Location,
        first: Outcomes,
        next: Location,
        to: Location,
    ) -> Option<()> {
        let issue = match loan.index {
            Some(k) => *self.bwf.borrow_set.location_map().get_index(k)?.0,
            None => {
                let TerminatorKind::Call { args, .. } = self.term(source)? else {
                    return None;
                };
                let [arg] = args.as_ref() else { return None };
                let receiver = arg.node.place()?;
                let issue = self.prior(receiver, source)?;
                let (dest, Rvalue::Ref(_, BorrowKind::Shared, place)) = self.assignment(issue)?
                else {
                    return None;
                };
                let holder = loan.reborrow_through.as_ref()?;
                if *dest != receiver
                    || receiver.as_local().is_none()
                    || !matches!(place.projection.as_slice(), [ProjectionElem::Deref])
                    || holder.id != PlaceId::local(place.local)
                    || !matches!(self.mir.local_decls[place.local].ty.kind(),ty::Ref(_,_,m) if !m.is_mut())
                {
                    return None;
                }
                issue
            }
        };
        let observed = self.at_issue(issue)?;
        (observed == *loan
            && self.ends(issue, loan, first.split, first.yes)
            && self.live_since(issue, loan.index, loan.region, first.no)
            && self.ends(issue, loan, next, to))
        .then_some(())
    }

    pub(super) fn literal_tests(&self, out: &mut [Proven]) {
        let tests = out.iter().filter_map(test).collect::<Vec<_>>();
        if tests.len() < 2 {
            return;
        }
        let mut changes = BTreeMap::new();
        for &(source, _, first, place, test) in &tests {
            let Some(a) = self.tested_outcomes(first) else {
                continue;
            };
            for &(again, issue, next, slot, retry) in &tests {
                if place != slot
                    || source != again
                    || test == retry
                    || issue != a.no
                    || !self
                        .prev
                        .get(&issue)
                        .is_some_and(|v| v.as_slice() == [a.split])
                    || issue.block != next.block
                    || issue.statement_index + 1 != next.statement_index
                {
                    continue;
                }
                let Some(b) = self.tested_outcomes(next) else {
                    continue;
                };
                if a.yes != b.yes {
                    continue;
                }
                let yes = MarkWitness::Edge(a.split, a.yes);
                let last = MarkWitness::Edge(next, b.split);
                let comparison = |cue: &Cue, expected: bool| {
                    matches!(cue, Cue::Comparison {
                        condition: None, written: None, slice: None, definition, value,
                    } if *definition == format!("{first:?}") && *value == expected)
                };
                let pair = Pair {
                    first,
                    next,
                    test: test.into(),
                    retry: retry.into(),
                    guard: None,
                    on_return: false,
                    combined: false,
                };
                for (i, p) in out.iter().enumerate() {
                    let Some(loan) = end(p) else { continue };
                    let combined = matches!(&p.domain.witness,MarkWitness::Union(edges)
                        if edges.len()==2 && edges.contains(&yes) && edges.contains(&last));
                    if !combined && p.domain.witness != yes {
                        continue;
                    }
                    if self.tested_region(loan, source, a, next, b.split).is_none() {
                        continue;
                    }
                    if combined {
                        if p.cue.is_none() && p.contrast.is_none() && p.route().is_empty() {
                            changes.insert(
                                i,
                                Pair {
                                    combined: true,
                                    ..pair.clone()
                                },
                            );
                        }
                        continue;
                    }
                    let outer = match (&p.contrast, p.cue()) {
                        (Some(c), None)
                            if comparison(&c.ended, true)
                                && comparison(&c.continues, false)
                                && c.other == a.no
                                && c.use_at.is_none()
                                && c.recipient.is_none() =>
                        {
                            None
                        }
                        (None, Some(c)) if comparison(c, true) && p.route() == [a.split] => None,
                        (None, Some(Cue::All(terms))) if p.route() == [a.split] => {
                            let [prefix, (u, v, cue)] = terms.as_slice() else {
                                continue;
                            };
                            if !comparison(cue, true)
                                || *u != format!("{:?}", a.split)
                                || *v != format!("{:?}", a.yes)
                            {
                                continue;
                            }
                            Some(prefix)
                        }
                        _ => continue,
                    };
                    for (j, q) in out.iter().enumerate() {
                        if q.contrast.is_some()
                            || end(q) != Some(loan)
                            || q.route() != [next]
                            || q.domain.witness != last
                        {
                            continue;
                        }
                        let guard = match q.cue() {
                            None if outer.is_none() => None,
                            Some(c) if outer.is_none() && comparison(c, false) => None,
                            Some(Cue::All(terms)) => {
                                let [(_, _, Cue::Boolean { tested, value }), (u, v, cue)] =
                                    terms.as_slice()
                                else {
                                    continue;
                                };
                                if outer.is_some_and(|earlier| earlier != &terms[0])
                                    || !comparison(cue, false)
                                    || *u != format!("{:?}", a.split)
                                    || *v != format!("{issue:?}")
                                {
                                    continue;
                                }
                                Some(format!("{} is {value}", tested.name))
                            }
                            _ => continue,
                        };
                        let addressed = Pair {
                            guard,
                            ..pair.clone()
                        };
                        changes.insert(i, addressed.clone());
                        changes.insert(
                            j,
                            Pair {
                                on_return: true,
                                ..addressed
                            },
                        );
                    }
                }
            }
        }
        for (i, pair) in changes {
            out[i].execution.literal_tests = Some(pair);
        }
        self.literal_limits(out);
    }

    /// The end of the reborrow, and the holder's final direct use,
    /// need not be on the same edge. Keep their witnesses separate.
    fn literal_limits(&self, out: &mut [Proven]) {
        let mut qualified = BTreeMap::new();
        for release in out.iter() {
            let Some(pair) = release.execution.literal_tests.as_ref() else {
                continue;
            };
            if pair.combined || pair.guard.is_some() {
                continue;
            }
            let Some(loan) = end(release) else { continue };
            let Some(through) = loan.reborrow_through.as_ref() else {
                continue;
            };
            let Some(a) = self.tested_outcomes(pair.first) else {
                continue;
            };
            let Some(b) = self.tested_outcomes(pair.next) else {
                continue;
            };
            let literal = |cue: &Cue, call: Location, yes: bool| {
                matches!(cue,
                Cue::Comparison{definition,value,condition:None,written:None,slice:None}
                if *definition==format!("{call:?}") && *value==yes)
            };
            let misses = |term: &(String, String, Cue), call, split, to| {
                term.0 == format!("{split:?}")
                    && term.1 == format!("{to:?}")
                    && literal(&term.2, call, false)
            };
            for (i, p) in out.iter().enumerate() {
                if p.contrast.is_some()
                    || p.both.is_some()
                    || p.departure.is_some()
                    || p.approach.is_some()
                    || p.execution.end_origin.is_some()
                    || p.execution.message.is_some()
                {
                    continue;
                }
                match p.fact() {
                    Fact::CallerBoundary {
                        holder,
                        boundary: Boundary::Reborrow { issue, region },
                        ..
                    } if holder == through
                        && *issue == loan.issue
                        && *region == loan.region
                        && p.domain.witness == release.domain.witness
                        && p.last_read.is_none()
                        && p.arm()
                            == Some((a.split, if pair.on_return { a.no } else { a.yes }))
                        && p.route() == [if pair.on_return { pair.next } else { a.split }]
                        && p.cue()
                            .is_some_and(|c| literal(c, pair.first, !pair.on_return)) => {}
                    Fact::DirectLimit {
                        holder,
                        limit: ReferenceLimitKind::Branch,
                        exposed: false,
                    } if pair.on_return
                        && holder == through
                        && p.domain.witness == MarkWitness::Edge(b.split, b.no)
                        && p.arm() == Some((b.split, b.no))
                        && p.route() == [b.split] =>
                    {
                        match p.cue() {
                            None => {}
                            Some(Cue::All(terms))
                                if matches!(terms.as_slice(),[x,y]
                               if misses(x,pair.first,a.split,a.no) && misses(y,pair.next,b.split,b.no)) =>
                                {}
                            _ => continue,
                        }
                    }
                    _ => continue,
                }
                qualified
                    .entry(i)
                    .and_modify(|p| *p = None)
                    .or_insert(Some(pair.clone()));
            }
        }
        for (i, pair) in qualified {
            out[i].execution.literal_tests = pair;
        }
    }
}
