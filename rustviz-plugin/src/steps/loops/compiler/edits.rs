//! Insert the named effect at the MIR cut and solve to the first
//! failed input. Recover causes by predecessor search, not from the
//! proposed verdict, a "last use", or rustc's diagnostic count.
use super::*;
use crate::steps::history::State;

#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd)]
struct Cursor {
    loc: Location,
    inserted: bool,
    arrival: Arrival,
    missing: bool,
}

type Predecessors = BTreeMap<Cursor, Vec<(Cursor, Option<Leg>)>>;

fn input(p: &Program, here: Cursor) -> Option<Demand> {
    if here.inserted {
        return Some(Demand::Edit);
    }
    p.schedule
        .moves
        .get(&here.loc)
        .map(|&i| Demand::Written(p.syntax.actions[i].variable.start))
}

pub(super) fn failures(b: &Body<'_>, p: &Program, edit: Location) -> Result<BTreeSet<Failure>> {
    let start = Cursor {
        loc: Location::START,
        inserted: edit == Location::START,
        arrival: Arrival::Entry,
        missing: false,
    };
    let mut work = VecDeque::from([start]);
    let mut parents = Predecessors::new();
    parents.insert(start, vec![]);
    let mut failed = vec![];
    while let Some(here) = work.pop_front() {
        let wanted = input(p, here);
        if let Some(demand) = wanted {
            if here.missing {
                failed.push((here, demand));
                continue;
            }
        }
        let mut enqueue = |to: Cursor, leg| {
            if !parents.contains_key(&to) {
                work.push_back(to);
            }
            parents.entry(to).or_default().push((here, leg));
        };
        if here.inserted {
            // Save k = move s and inspect k. No old instruction has
            // executed at loc yet. k's eventual drop needs no s.
            enqueue(
                Cursor {
                    inserted: false,
                    missing: true,
                    ..here
                },
                None,
            );
            continue;
        }
        let missing = if p.schedule.stores.contains_key(&here.loc) {
            false
        } else {
            here.missing || wanted.is_some()
        };
        for (loc, leg) in p.schedule.ordinary(b, here.loc) {
            let arrival = if leg == Some(Leg::Back) {
                Arrival::Again
            } else {
                here.arrival
            };
            enqueue(
                Cursor {
                    loc,
                    arrival,
                    missing,
                    inserted: loc == edit,
                },
                leg,
            );
        }
    }
    let mut causes = BTreeSet::new();
    for (bad, needed) in failed {
        let mut pending = vec![(bad, Vec::new())];
        let mut seen = BTreeSet::new();
        let mut found = false;
        while let Some((to, route)) = pending.pop() {
            if !seen.insert(to) {
                continue;
            }
            for &(from, part) in &parents[&to] {
                let mut path = route.clone();
                path.extend(part);
                if let Some(lost) = input(p, from) {
                    ensure!(!from.missing, "failed input cannot supply a loss");
                    path.reverse();
                    causes.insert(Failure {
                        lost,
                        on: from.arrival,
                        route: path,
                        needed,
                        when: bad.arrival,
                    });
                    found = true;
                } else {
                    ensure!(
                        from.missing && !p.schedule.stores.contains_key(&from.loc),
                        "missing bit across installation"
                    );
                    pending.push((from, path));
                }
            }
        }
        ensure!(found, "failed input without a reaching loss");
    }
    Ok(causes)
}

pub(super) fn questions(b: &Body<'_>, p: &Program, ports: &[Port]) -> Result<Vec<Question>> {
    let mut results = BTreeMap::new();
    for (&loc, &at) in &p.schedule.cuts {
        if at == Point::Test {
            continue;
        }
        let failures = failures(b, p, loc)?;
        // The occupancy union here has already been compared with
        // MaybeUninitializedPlaces. Each parameter has an argument
        // initialization which survives every visit. No loan survives
        // the inserted let inspection or exists in the original.
        let arrivals: Vec<_> = ports.iter().filter(|v| v.here.at == at).collect();
        let absent = arrivals
            .iter()
            .any(|v| matches!(v.here.value, Holding::Lost(_)));
        let mut cases = vec![];
        for port in arrivals {
            let visit = port.here.clone();
            let slots = std::array::from_fn(|i| {
                let l = Local::from_usize(i + 1);
                let mutable = b.local_decls[l].mutability.is_mut();
                let copy = b.local_decls[l].ty.is_bool();
                let read = copy || !absent;
                let state = if copy {
                    State::Full(p.names[i].token.start)
                } else {
                    match visit.value {
                        Holding::Lost(o) => State::Moved(o.site),
                        Holding::Own(o) => State::Full(o.site),
                    }
                };
                Answer {
                    state,
                    read,
                    exclusive: read && mutable,
                    take: (!copy).then_some(failures.is_empty()),
                    assign: mutable,
                    through: None,
                    hidden_by: None,
                    demands: Vec::new(),
                    invalid: None,
                    interference: None,
                }
            });
            cases.push(Case { visit, slots });
        }
        ensure!(
            !cases.is_empty()
                && results
                    .insert(
                        at,
                        Question {
                            at,
                            cases,
                            failures
                        }
                    )
                    .is_none(),
            "non-unique cut"
        );
    }
    Ok(results.into_values().collect())
}
