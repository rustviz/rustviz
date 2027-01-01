//! What is true at a written break? One premise per arrival, already
//! checked against that visit's answer. The order here is the order of
//! the visits, independent of the ordering or coalescing of glyphs.
use super::*;
use crate::steps::{
    answer::Permissions,
    words::{Join, Line},
    written::Binding,
};

fn readable(line: &Line) -> bool {
    match line {
        Line::Full(..) | Line::Reference(..) | Line::MutableReference(..) => true,
        Line::Borrowed {
            restriction,
            hidden,
            ..
        } => hidden.is_none() && !matches!(restriction.mutable, Some((_, BorrowKind::Mutable))),
        Line::Invalid { .. } | Line::Empty(_) | Line::Lost { .. } | Line::Shadow { .. } => false,
        Line::Joined(..) => unreachable!("not a premise"),
    }
}

pub(in crate::steps::audit) fn conclusion(
    binding: &Binding,
    word: &Claim,
    premises: &[&Claim],
) -> Result<()> {
    let Claim::AtBreak(line, rights) = word else {
        bail!("no statement at a break")
    };
    ensure!(!premises.is_empty(), "statement with no visits");
    let mut arrivals = Vec::with_capacity(premises.len());
    for claim in premises {
        let Claim::AtBreak(local, actual) = claim else {
            bail!("non-statement premise")
        };
        ensure!(
            actual == rights && !matches!(local, Line::Joined(..)),
            "wrong permissions or premise at join"
        );
        arrivals.push(local);
    }
    ensure!(
        rights.read() == arrivals.iter().all(|a| readable(a)),
        "wrong read permission at break"
    );
    // The through permission, too, must hold on every arrival.
    // A readable reference on one visit can be missing on another.
    let through = matches!(binding.ty, Kind::Mutable(_)).then(|| crate::steps::answer::Through {
        read: rights.read(),
        write: rights.read()
            && arrivals
                .iter()
                .all(|l| matches!(l, Line::MutableReference(..))),
    });
    ensure!(
        rights.through() == through,
        "wrong joined permission through a pointer"
    );
    match line {
        Line::Joined(form, selected) => {
            for arrival in &arrivals {
                let winner = match arrival {
                    Line::Shadow { spelling, by, .. } => Some((spelling, by)),
                    Line::Invalid { hidden, .. } | Line::Borrowed { hidden, .. } => {
                        hidden.as_ref().map(|(a, b)| (a, b))
                    }
                    _ => None,
                };
                ensure!(
                    selected.as_ref().map(|(a, b)| (a, b)) == winner,
                    "wrong lookup at join"
                );
            }
            joined(binding, form, *rights, &arrivals, selected.is_some())
        }
        Line::Borrowed {
            until, restriction, ..
        } => {
            // A keeper might have only its lifetime left.
            ensure!(
                restriction.lifetime
                    == arrivals
                        .iter()
                        .any(|a| matches!(a,Line::Borrowed {restriction:r,..} if r.lifetime)),
                "wrong claim of a moved holder"
            );
            // Compare each whole premise
            // before collapsing distinct last uses on the same row.
            let mut dates = BTreeSet::new();
            let mut expected = line.clone();
            for premise in arrivals {
                let Line::Borrowed {
                    until: date,
                    restriction: r,
                    ..
                } = premise
                else {
                    bail!("missing restriction")
                };
                let Line::Borrowed {
                    until,
                    restriction: limit,
                    ..
                } = &mut expected
                else {
                    unreachable!()
                };
                limit.lifetime = r.lifetime;
                until.clone_from(date);
                ensure!(
                    date.len() == 1 && &expected == premise,
                    "different loans at break"
                );
                dates.insert(date[0]);
            }
            ensure!(
                dates.into_iter().eq(until.iter().copied()),
                "wrong end dates"
            );
            Ok(())
        }
        Line::Full(..)
        | Line::Empty(_)
        | Line::Reference(..)
        | Line::MutableReference(..)
        | Line::Invalid { .. }
        | Line::Shadow { .. }
        | Line::Lost { .. } => {
            ensure!(arrivals.iter().all(|&a| a == line), "nonuniform statement");
            Ok(())
        }
    }
}

// Check the assertion in both directions. Every alternative has a
// witness and every arrival explains one of the alternatives.
fn joined(
    b: &Binding,
    form: &Join,
    rights: Permissions,
    arrivals: &[&Line],
    hidden: bool,
) -> Result<()> {
    let label = &b.label;
    let valid = match form {
        Join::MaybeEmpty(name) | Join::Unavailable { name, .. } => {
            let mut occupied = false;
            let mut vacant = false;
            let mut moves = BTreeSet::new();
            for line in arrivals {
                match line {
                    Line::Full(..)
                    | Line::Reference(..)
                    | Line::MutableReference(..)
                    | Line::Shadow {
                        value: Hidden::Full,
                        ..
                    } => occupied = true,
                    Line::Empty(_)
                    | Line::Shadow {
                        value: Hidden::Empty,
                        ..
                    } => vacant = true,
                    Line::Lost { line, .. }
                    | Line::Shadow {
                        value: Hidden::Moved(line),
                        ..
                    } => {
                        moves.insert(*line);
                    }
                    _ => bail!("omitted reason for loss"),
                }
            }
            let states = if let Join::Unavailable {
                lines,
                possible,
                empty,
                ..
            } = form
            {
                !moves.is_empty()
                    && moves.into_iter().eq(lines.iter().copied())
                    && *possible == occupied
                    && *empty == vacant
            } else {
                occupied && vacant && moves.is_empty()
            };
            name == label && states && !rights.read()
        }
        Join::InvalidOnWays {
            name,
            via,
            obstacles,
            moves,
            empty,
        } => {
            ensure!(b.ty.has_lifetimes(), "obstacle without a lifetime");
            let mut lost = BTreeSet::new();
            let mut vacant = false;
            let mut mentions_call = false;
            let mut evidence =
                BTreeMap::<(&str, bool), (usize, BTreeMap<&Why, BTreeSet<usize>>)>::new();
            for line in arrivals {
                match line {
                    Line::Invalid {
                        name: r,
                        via: why,
                        owner,
                        through,
                        cause,
                        line,
                        ..
                    } if r == name => {
                        // Only a conflict on a required input
                        // contributes a signature to the conclusion.
                        if let Some(result) = why {
                            ensure!(
                                why == via && !through && result.owners.contains(owner),
                                "unrelated owner of a result"
                            );
                            mentions_call = true;
                        }
                        let (count, witnesses) = evidence.entry((owner, *through)).or_default();
                        *count += 1;
                        let clause = match cause {
                            Why::Activation(None) | Why::Reservation => &Why::Borrow,
                            _ => cause,
                        };
                        witnesses.entry(clause).or_default().insert(*line);
                    }
                    Line::Full(..) if !reference(&b.ty) => {}
                    Line::Reference(..)
                    | Line::MutableReference(..)
                    | Line::Shadow {
                        value: Hidden::Full,
                        ..
                    } => {}
                    Line::Lost { line, .. }
                    | Line::Shadow {
                        value: Hidden::Moved(line),
                        ..
                    } => {
                        lost.insert(*line);
                    }
                    Line::Empty(_)
                    | Line::Shadow {
                        value: Hidden::Empty,
                        ..
                    } => vacant = true,
                    _ => bail!("lost fact at an unusable reference"),
                }
            }
            for o in obstacles {
                let (count, mut witnesses) = evidence
                    .remove(&(o.owner.as_str(), o.through))
                    .context("wrong or repeated place of loss")?;
                ensure!(
                    o.possible == (count < arrivals.len()),
                    "wrong certainty of loss"
                );
                for (change, dates) in &o.causes {
                    let expected = witnesses
                        .remove(change)
                        .context("invented or repeated cause")?;
                    ensure!(
                        expected.into_iter().eq(dates.iter().copied()),
                        "wrong dates of loss"
                    );
                }
                ensure!(witnesses.is_empty(), "missing obstacle");
            }
            name == label
                && mentions_call == via.is_some()
                && !obstacles.is_empty()
                && evidence.is_empty()
                && vacant == *empty
                && lost.into_iter().eq(moves.iter().copied())
                && !rights.read()
        }
        Join::EitherOwner {
            name,
            first,
            second,
        } => {
            name == label
                && first != second
                && rights.read()
                && matches!(arrivals,
                    [Line::Reference(a, Referent::Local(x)), Line::Reference(b, Referent::Local(y))]
                    if a == name && b == name && x == first && y == second)
        }
        Join::MaybeBorrowed {
            owner,
            holder,
            moved,
            until,
        } => {
            let [left, right] = arrivals else {
                bail!("expected two alternatives")
            };
            let (loan, other) = if matches!(left, Line::Borrowed { .. }) {
                (*left, *right)
            } else {
                (*right, *left)
            };
            let has_loan = matches!(loan,
                Line::Borrowed {
                    restriction, owner:x, holders, several:false, until:end, hidden:_
                } if *restriction == Restriction::default()
                    && x == owner && holders == std::slice::from_ref(holder)
                    && end == &[*until]);
            let alternative = match (moved, other) {
                (None, Line::Full(..)) => rights.read(),
                (
                    None,
                    Line::Shadow {
                        value: Hidden::Full,
                        ..
                    },
                ) => hidden && !rights.read(),
                (
                    Some(date),
                    Line::Lost { line, .. }
                    | Line::Shadow {
                        value: Hidden::Moved(line),
                        ..
                    },
                ) => !rights.read() && date == line,
                _ => false,
            };
            owner == label
                && b.ty == Kind::STRING
                && rights.refuses_assignment()
                && has_loan
                && alternative
        }
    };
    ensure!(valid, "joined sentence contradicts its visits");
    Ok(())
}
