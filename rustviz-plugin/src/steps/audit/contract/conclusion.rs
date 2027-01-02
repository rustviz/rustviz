//! What is true at a written break? One premise per arrival, already
//! checked against that visit's answer. The order here is the order of
//! the visits, independent of the ordering or coalescing of glyphs.
use super::*;
use crate::steps::{
    answer::Permissions,
    words::{Across, Extension, Join, Line, Need, WouldKeep},
    written::Binding,
};

fn readable(line: &Line) -> bool {
    match line {
        Line::Full(..) | Line::Reference(..) | Line::MutableReference(..) => true,
        Line::Borrowed {
            restrictions,
            hidden,
            ..
        } => {
            hidden.is_none()
                && restrictions
                    .iter()
                    .all(|r| r.access.kind != BorrowKind::Mutable)
        }
        Line::Invalid { .. } | Line::Empty(_) | Line::Lost { .. } | Line::Shadow { .. } => false,
        Line::Joined(..) => unreachable!("not a premise"),
    }
}

/// Premises describe the local claim. The joint conclusion also
/// needs the addresses, the identity and certainty of conflicting
/// actions, and evidence of any conflict added by a new read.
#[derive(Default)]
pub(in crate::steps::audit) struct JointEvidence {
    pub targets: Vec<Referent>,
    pub via: Option<WouldKeep>,
    pub extension: Option<Extension>,
    pub certain: BTreeSet<usize>,
    // Arrival to first byte of the actual obstacle. Two actions
    // on the same line may be distinct operations.
    pub obstacles: BTreeMap<usize, usize>,
}

pub(in crate::steps::audit) fn conclusion(
    binding: &Binding,
    word: &Claim,
    premises: &[&Claim],
) -> Result<()> {
    check_conclusion(binding, word, premises, &JointEvidence::default())
}

pub(in crate::steps::audit) fn check_conclusion(
    binding: &Binding,
    word: &Claim,
    premises: &[&Claim],
    evidence: &JointEvidence,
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
    let actual = arrivals.iter().all(|a| readable(a));
    let extended = evidence.extension.is_some();
    ensure!(
        !extended || (actual && reference(&binding.ty)),
        "false obstruction to an otherwise permitted edit"
    );
    if extended || evidence.targets.len() > 1 {
        ensure!(
            matches!(line, Line::Joined(Join::Across(_), _)),
            "lost alternatives"
        );
    }
    ensure!(
        rights.read() == (actual && !extended),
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
            joined(binding, form, *rights, &arrivals, evidence)
        }
        Line::Borrowed { until, .. } => {
            // Compare each whole premise
            // before collapsing distinct last uses on the same row.
            let mut dates = BTreeSet::new();
            let mut expected = line.clone();
            for premise in arrivals {
                let Line::Borrowed { until: date, .. } = premise else {
                    bail!("missing restriction")
                };
                let Line::Borrowed { until, .. } = &mut expected else {
                    unreachable!()
                };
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
    evidence: &JointEvidence,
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
        Join::Across(a) => {
            evidence.exact(b, a, arrivals)?;
            true
        }
    };
    ensure!(valid, "joined sentence contradicts its visits");
    Ok(())
}

// Invert the alternatives. Check the extent of each qualifier from
// its own supporting premises. A holder can count once for a name
// while accounting for several loans. An operation need only be the
// first conflict on one arrival to be a reason for refusing a use.
impl JointEvidence {
    fn exact(&self, b: &Binding, a: &Across, arrivals: &[&Line]) -> Result<()> {
        ensure!(
            b.label == a.name
                && a.via == self.via
                && a.extension == self.extension
                && a.targets == self.targets,
            "wrong subject, return, extension or set of objects"
        );
        let mut empty = false;
        let mut moved = BTreeSet::new();
        let mut last = BTreeSet::new();
        let mut several = false;
        let mut causes = Vec::new();
        let mut uses = Vec::new();
        let mut needed = false;
        let mut restricted = 0;
        for (i, l) in arrivals.iter().enumerate() {
            match l {
                Line::Empty(_)
                | Line::Shadow {
                    value: Hidden::Empty,
                    ..
                } => empty = true,
                Line::Lost { line, .. }
                | Line::Shadow {
                    value: Hidden::Moved(line),
                    ..
                } => {
                    moved.insert(*line);
                }
                Line::Invalid {
                    name,
                    owner,
                    through,
                    cause,
                    line,
                    via,
                    ..
                } => {
                    ensure!(
                        reference(&b.ty) && name == &a.name,
                        "wrong invalid reference"
                    );
                    if let Some(call) = via {
                        ensure!(
                            call.owners
                                .contains(&crate::steps::audit::borrowed_name(owner, *through)),
                            "unrelated owner of a result"
                        );
                        if let Some(common) = &a.via {
                            // A premise accounts for exactly one of the complete
                            // owner sets recovered for the common supplying call.
                            let mut extra = call.owners.clone();
                            extra.retain(|owner| !common.owners.contains(owner));
                            extra.sort();
                            ensure!(
                                call.signature == common.signature
                                    && call.alternatives.is_empty()
                                    && common.owners.iter().all(|o| call.owners.contains(o))
                                    && if common.alternatives.is_empty() {
                                        extra.is_empty()
                                    } else {
                                        common.alternatives.contains(&extra)
                                    },
                                "different signatures or owners at join"
                            );
                            needed = true;
                        }
                    }
                    // Only an implicit read of this same target
                    // warrants absorbing its assignment clause.
                    let update = *cause == Why::Assignment
                        && self.obstacles.get(&i).is_some_and(|at| {
                            arrivals.iter().enumerate().any(|(j, l)| {
                                self.obstacles.get(&j) == Some(at)
                                    && matches!(
                                        l,
                                        Line::Invalid {
                                            cause: Why::Update,
                                            ..
                                        }
                                    )
                            })
                        });
                    causes.push((
                        owner,
                        *through,
                        if update {
                            &Why::Update
                        } else {
                            cause.phrase_key()
                        },
                        *line,
                        self.certain.contains(&i),
                    ));
                }
                Line::Borrowed {
                    restrictions,
                    until,
                    several: many,
                    owner,
                    ..
                } => {
                    ensure!(owner == &a.name && until.len() == 1, "wrong ongoing demand");
                    last.insert(until[0]);
                    several |= *many;
                    restricted += 1;
                    for r in restrictions {
                        for k in &r.holders {
                            uses.push((r.access, k, i));
                        }
                    }
                }
                Line::Full(..)
                | Line::MutableReference(..)
                | Line::Reference(..)
                | Line::Shadow {
                    value: Hidden::Full,
                    ..
                } => {}
                Line::Joined(..) => bail!("unexpected conclusion as premise"),
            }
        }
        ensure!(a.via.is_none() || needed, "unrelated result at join");
        ensure!(
            empty == a.empty
                && moved.into_iter().eq(a.moves.iter().copied())
                && several == a.several
                && last.into_iter().eq(a.until.iter().copied()),
            "missing or wrong dates"
        );
        // Read the conjunction literally. Every named keeper must
        // have the identical set of arrivals as every other one in
        // this clause. Check the exact need even for the weaker
        // wording chosen for the whole group.
        let mut groups = BTreeSet::new();
        for r in &a.restrictions {
            let mut support = None;
            for k in &r.holders {
                let mut found = BTreeSet::new();
                let mut need = None;
                let mut sources = BTreeSet::new();
                uses.retain(|&(access, u, i)| {
                    if access != r.access
                        || u.by != k.by
                        || u.name != k.name
                        || (u.need == Need::Input) != (k.need == Need::Input)
                    {
                        return true;
                    }
                    found.insert(i);
                    need = need.max(Some(u.need));
                    sources.insert(&u.from);
                    false
                });
                let source = if sources.len() == 1 {
                    sources.pop_first().unwrap().as_ref()
                } else {
                    None
                };
                ensure!(source == k.from.as_ref(), "wrong common supplier");
                ensure!(
                    need == Some(k.need) && r.possible == (found.len() != arrivals.len()),
                    "wrong keeper or certainty of a borrow"
                );
                ensure!(
                    support.get_or_insert_with(|| found.clone()) == &found,
                    "conjunction without common witnesses"
                );
            }
            ensure!(
                groups.insert((r.access, support.context("no keeper")?)),
                "split explanation"
            );
        }
        ensure!(uses.is_empty(), "missing keeper");
        let complementary = arrivals.len() == 2
            && restricted == 1
            && !a.moves.is_empty()
            && !a.several
            && a.restrictions.len() == 1
            && a.restrictions[0].access.direct_shared()
            && a.restrictions[0].holders.len() == 1
            && a.restrictions[0].holders[0].need < Need::Lifetime;
        ensure!(a.opposite == complementary, "wrong opposition of arms");
        for o in &a.obstacles {
            ensure!(!o.causes.is_empty(), "no cause of loss");
            let mut fixed = None;
            let mut count = 0;
            for (cause, rows) in &o.causes {
                ensure!(!rows.is_empty(), "undated loss");
                for row in rows {
                    let mut n = 0;
                    causes.retain(|&(label, through, why, line, certain)| {
                        if label != &o.owner || through != o.through || why != cause || line != *row
                        {
                            return true;
                        }
                        // Where a conditional and an unconditional
                        // occurrence share a line, pay them separately.
                        if o.possible && certain {
                            return true;
                        }
                        if fixed.is_some_and(|p| p != certain) {
                            return true;
                        }
                        fixed = Some(certain);
                        n += 1;
                        false
                    });
                    ensure!(n != 0, "invented loss");
                    count += n;
                }
            }
            ensure!(
                o.possible == (fixed == Some(false) && count < arrivals.len()),
                "wrong certainty of an access"
            );
            if fixed == Some(true) {
                ensure!(
                    o.causes.len() == 1 && o.causes[0].1.len() == 1,
                    "alternative given for certain access"
                );
            }
        }
        ensure!(causes.is_empty(), "missing cause of loss");
        Ok(())
    }
}
