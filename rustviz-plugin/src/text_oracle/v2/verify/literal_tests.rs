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
    (loan.index.is_some()
        && loan.kind == LoanKind::Shared
        && loan.receiver.is_none()
        && p.departure.is_none()
        && p.approach.is_none()
        && p.both.is_none()
        && p.execution.end_origin.is_none()
        && p.execution.message.is_none())
    .then_some(loan)
}

impl Compiler<'_, '_> {
    pub(super) fn literal_tests(&self, out: &mut [Proven]) {
        let tests = out.iter().filter_map(test).collect::<Vec<_>>();
        if tests.len() < 2 {
            return;
        }
        let mut changes = vec![];
        for (i, p) in out.iter().enumerate() {
            let Some(choice) = &p.contrast else { continue };
            let Some(loan) = end(p) else { continue };
            let MarkWitness::Edge(split, _) = p.domain.witness else {
                continue;
            };
            let Cue::Comparison {
                definition,
                value: true,
                ..
            } = &choice.ended
            else {
                continue;
            };
            if !matches!(&choice.continues,Cue::Comparison {definition:d,value:false,..} if d==definition)
                || p.cue.is_some()
                || choice.use_at.is_some()
                || choice.recipient.is_some()
            {
                continue;
            }
            let Some(&(source, _, first, place, test)) = tests
                .iter()
                .find(|(_, _, c, _, _)| format!("{c:?}") == *definition)
            else {
                continue;
            };
            if !self.real_edge(first, split) {
                continue;
            }
            for &(again, issue, next, slot, retry) in &tests {
                if place != slot
                    || source != again
                    || test == retry
                    || choice.other != issue
                    || !self
                        .prev
                        .get(&issue)
                        .is_some_and(|v| v.as_slice() == [split])
                    || issue.block != next.block
                    || issue.statement_index + 1 != next.statement_index
                {
                    continue;
                }
                for (j, q) in out.iter().enumerate() {
                    if q.contrast.is_some() || end(q) != Some(loan) || q.route() != [next] {
                        continue;
                    }
                    let MarkWitness::Edge(last, to) = q.domain.witness else {
                        continue;
                    };
                    if next != last || !self.real_edge(next, to) {
                        continue;
                    }
                    let guard = match q.cue() {
                        // A generic route can lack a named outer test.
                        // The sole incoming edge still proves that the
                        // first comparison failed before this call.
                        None => None,
                        Some(c) if *c == choice.continues => None,
                        Some(Cue::All(terms)) => {
                            let [(_, _, Cue::Boolean { tested, value }), (a, b, cue)] =
                                terms.as_slice()
                            else {
                                continue;
                            };
                            if *cue != choice.continues
                                || *a != format!("{split:?}")
                                || *b != format!("{issue:?}")
                            {
                                continue;
                            }
                            Some(format!("{} is {value}", tested.name))
                        }
                        _ => continue,
                    };
                    let pair = Pair {
                        first,
                        next,
                        test: test.into(),
                        retry: retry.into(),
                        guard,
                        on_return: false,
                    };
                    changes.push((i, j, pair))
                }
            }
        }
        for (i, j, pair) in changes {
            out[i].execution.literal_tests = Some(pair.clone());
            out[j].execution.literal_tests = Some(Pair {
                on_return: true,
                ..pair
            });
        }
    }
}
