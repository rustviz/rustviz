//! Source interpretation. This side sees no instructions or flags.
use super::*;
use crate::steps::{history::State, written::Function};
use anyhow::{bail, ensure, Result};
use std::collections::{BTreeMap, VecDeque};

fn occupant(value: Holding) -> Option<Origin> {
    match value {
        Holding::Own(old) => Some(old),
        Holding::Lost(_) => None,
    }
}

fn advance(syntax: &Syntax, here: &Visit) -> Result<Vec<Edge>> {
    use Point::*;
    let go = |step, at| Edge {
        step,
        next: Some(Visit { at, ..here.clone() }),
    };
    let read = syntax.test.start;
    Ok(match here.at {
        Before => vec![go(Step::Entry, Test)],
        Test => vec![
            go(Step::Enter { read }, Body(0)),
            go(Step::Leave { read }, After),
        ],
        Body(i) => {
            let mut next = here.clone();
            let step = if let Some(a) = syntax.actions.get(i) {
                next.at = Body(i + 1);
                let site = a.variable.start;
                let event = Origin {
                    site,
                    age: Age::Here,
                };
                match a.kind {
                    Operation::Replace => {
                        next.installed.insert(site);
                        next.value = Holding::Own(event);
                        Step::Store {
                            target: site,
                            result: a.helper.start,
                            drop: occupant(here.value),
                        }
                    }
                    Operation::Take => {
                        let Some(argument) = occupant(here.value) else {
                            bail!("taking a missing String at {site}")
                        };
                        next.value = Holding::Lost(event);
                        Step::Take {
                            source: site,
                            argument,
                            call: a.helper.start,
                        }
                    }
                }
            } else {
                next.at = Test;
                next.arrival = Arrival::Again;
                let (Holding::Own(ref mut o) | Holding::Lost(ref mut o)) = next.value;
                if o.age == Age::Here {
                    o.age = Age::Earlier;
                }
                Step::Back
            };
            vec![Edge {
                step,
                next: Some(next),
            }]
        }
        After => vec![Edge {
            step: Step::Close {
                drop: occupant(here.value),
                order: [1, 0],
            },
            next: None,
        }],
    })
}

type Graph = BTreeMap<Visit, Vec<Edge>>;

// Start on the outgoing side of the insertion. Returning to this
// spelling counts even if the unedited body never reads the String.
fn first_demand(graph: &Graph, start: &Visit) -> bool {
    let mut work = vec![(start, false)];
    let mut seen = BTreeSet::new();
    while let Some((from, moved)) = work.pop() {
        if moved && from.at == start.at {
            return true;
        }
        if !seen.insert(from) {
            continue;
        }
        for edge in &graph[from] {
            match edge.step {
                Step::Store { .. } | Step::Close { .. } => continue,
                Step::Take { .. } => return true,
                _ => work.push((edge.next.as_ref().unwrap(), true)),
            }
        }
    }
    false
}

// A successful move is the only way to open a loss. Keep the edited
// run separate from the original, stopping at the first failed input.
// There is no silent trip between a loss and a failed input here:
// a body containing either endpoint revisits it or refills each trip.
fn witnesses(graph: &Graph, root: &Visit, edit: Point) -> BTreeSet<Failure> {
    let mut seen = BTreeSet::new();
    let mut failures = BTreeSet::new();
    let mut work = vec![(root, None::<(Demand, Arrival, Vec<Leg>)>)];
    while let Some((here, mut loss)) = work.pop() {
        if !seen.insert((here, loss.as_ref().map(|(d, a, _)| (*d, *a)))) {
            continue;
        }
        let consume =
            |prev: &mut Option<(Demand, Arrival, Vec<Leg>)>, needed, out: &mut BTreeSet<_>| {
                if let Some((lost, on, route)) = prev.take() {
                    out.insert(Failure {
                        lost,
                        on,
                        route,
                        needed,
                        when: here.arrival,
                    });
                    return false;
                }
                *prev = Some((needed, here.arrival, vec![]));
                true
            };
        if here.at == edit && !consume(&mut loss, Demand::Edit, &mut failures) {
            continue;
        }
        for edge in &graph[here] {
            let Some(to) = &edge.next else { continue };
            let mut carried = loss.clone();
            let part = match edge.step {
                Step::Entry => Some(Leg::Entry),
                Step::Enter { .. } => Some(Leg::Enter),
                Step::Leave { .. } => Some(Leg::Leave),
                Step::Back => Some(Leg::Back),
                Step::Store { .. } => {
                    carried = None;
                    None
                }
                Step::Take { source, .. } => {
                    if !consume(&mut carried, Demand::Written(source), &mut failures) {
                        continue;
                    }
                    None
                }
                Step::Close { .. } => unreachable!(),
            };
            if let (Some((_, _, route)), Some(part)) = (&mut carried, part) {
                route.push(part);
            }
            work.push((to, carried));
        }
    }
    failures
}

fn answer(state: State, read: bool, mutable: bool, take: Option<bool>) -> Answer {
    Answer {
        state,
        read,
        exclusive: mutable && read,
        assign: mutable,
        take,
        hidden_by: None,
        demands: vec![],
        invalid: None,
        interference: None,
        through: None,
    }
}

fn questions(graph: &Graph, root: &Visit, f: &Function) -> Result<Vec<Question>> {
    let mut domains = BTreeMap::<Point, Vec<&Visit>>::new();
    for here in graph.keys().filter(|v| v.at != Point::Test) {
        domains.entry(here.at).or_default().push(here);
    }
    let mut questions = vec![];
    for (at, domain) in domains {
        let full = domain.iter().all(|v| occupant(v.value).is_some());
        let permit = full && !domain.iter().any(|v| first_demand(graph, v));
        let failures = witnesses(graph, root, at);
        ensure!(
            permit == failures.is_empty(),
            "a refusal must have a first failure"
        );
        let cases = domain
            .into_iter()
            .map(|v| {
                let state = match v.value {
                    Holding::Own(r) => State::Full(r.site),
                    Holding::Lost(r) => State::Moved(r.site),
                };
                let [c, s] = &f.bindings[..] else {
                    unreachable!()
                };
                Case {
                    visit: v.clone(),
                    slots: [
                        answer(State::Full(c.token.start), true, c.mutable, None),
                        answer(state, full, s.mutable, Some(permit)),
                    ],
                }
            })
            .collect();
        questions.push(Question {
            at,
            cases,
            failures,
        });
    }
    Ok(questions)
}

fn breaks(file: &File, f: &Function, s: &Syntax) -> Vec<Newline> {
    let mut intervals = vec![(s.outer.first, s.statement.first, Point::Before)];
    let mut from = s.body.first;
    for (i, a) in s.actions.iter().enumerate() {
        intervals.push((from, a.statement.first, Point::Body(i)));
        from = a.statement.last;
    }
    intervals.push((from, s.body.last, Point::Body(s.actions.len())));
    // The statement's last token can be a semicolon on the next
    // line. The ungrouped unit expression is complete at its brace.
    intervals.push((s.expression.last, s.outer.last, Point::After));
    (s.outer.first + 1..=s.outer.last)
        .map(|row| {
            let at = if f.in_comment.contains(&row) {
                Boundary::Comment
            } else if let Some(&(_, _, p)) =
                intervals.iter().find(|&&(a, b, _)| a < row && row <= b)
            {
                Boundary::Gap(p)
            } else {
                Boundary::Unfinished
            };
            Newline {
                byte: file.lines[row - 1] - 1,
                row,
                at,
            }
        })
        .collect()
}

pub(super) fn evaluate(file: &File, f: &Function, syntax: &Syntax) -> Result<History> {
    let site = f.bindings[1].token.start;
    let root = Visit {
        at: Point::Before,
        arrival: Arrival::Entry,
        value: Holding::Own(Origin {
            site,
            age: Age::Argument,
        }),
        installed: BTreeSet::from([site]),
    };
    let mut graph = Graph::new();
    let mut ranks = BTreeMap::new();
    let mut queue = VecDeque::from([(root.clone(), 0)]);
    while let Some((here, rank)) = queue.pop_front() {
        if graph.contains_key(&here) {
            continue;
        }
        let outgoing = advance(syntax, &here)?;
        for next in outgoing.iter().filter_map(|e| e.next.clone()) {
            queue.push_back((next, rank + 1));
        }
        ranks.insert(here.clone(), rank);
        graph.insert(here, outgoing);
    }
    let questions = questions(&graph, &root, f)?;
    let ports = graph
        .into_iter()
        .map(|(here, outgoing)| Port {
            rank: ranks[&here],
            here,
            outgoing,
        })
        .collect();
    Ok(History {
        ports,
        questions,
        newlines: breaks(file, f, syntax),
    })
}
