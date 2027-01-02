//! What is true at a written break? One premise per arrival, already
//! checked against that visit's answer. The order here is the order of
//! the visits, independent of the ordering or coalescing of glyphs.
use super::*;
mod fields;
use crate::steps::{
    answer::Permissions,
    words::{Across, Act, Coverage, Extension, Join, Line, Movement, Need, WouldKeep},
    written::Binding,
};

/// A root and each displayed field owe their own read statement.
#[derive(Clone, Copy)]
pub(in crate::steps::audit) struct ColumnName<'a> {
    label: &'a String,
    ty: &'a Kind,
    // A field of p can be inaccessible because p has expired,
    // even when the field's own type has no references.
    base: &'a Kind,
}
impl<'a> From<&'a Binding> for ColumnName<'a> {
    fn from(b: &'a Binding) -> Self {
        Self {
            label: &b.label,
            ty: &b.ty,
            base: &b.ty,
        }
    }
}
impl<'a> From<(&'a Column, &'a Binding)> for ColumnName<'a> {
    fn from((c, owner): (&'a Column, &'a Binding)) -> Self {
        Self {
            label: &c.label,
            ty: &c.kind,
            base: &owner.ty,
        }
    }
}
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
        Line::Record(r) => {
            r.hidden.is_none()
                && r.missing.is_empty()
                && r.loans.iter().all(|x| x.access.kind != BorrowKind::Mutable)
        }
        Line::MissingRoot { .. }
        | Line::Invalid { .. }
        | Line::Empty(_)
        | Line::Lost { .. }
        | Line::Shadow { .. } => false,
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
    pub arrivals: u64,
    /// Arrivals through at least one of the cited move tokens.
    pub moved: u64,
    pub field_moves: BTreeMap<String, u64>,
    // Arrival to the actual written obstacle, including its full
    // support even when it is first on a single arrival.
    pub obstacles: BTreeMap<usize, Act>,
    // The original input can be a part of the conflicting place.
    pub inputs: BTreeMap<usize, String>,
}

pub(in crate::steps::audit) fn conclusion<'a>(
    binding: impl Into<ColumnName<'a>>,
    word: &Claim,
    premises: &[&Claim],
) -> Result<()> {
    ensure!(
        (1..=64).contains(&premises.len()),
        "wrong number of premises"
    );
    check_conclusion(
        binding,
        word,
        premises,
        &JointEvidence {
            arrivals: u64::MAX >> (64 - premises.len()),
            ..JointEvidence::default()
        },
    )
}

pub(in crate::steps::audit) fn check_conclusion<'a>(
    binding: impl Into<ColumnName<'a>>,
    word: &Claim,
    premises: &[&Claim],
    evidence: &JointEvidence,
) -> Result<()> {
    let binding = binding.into();
    let Claim::AtBreak(line, rights) = word else {
        bail!("no statement at a break")
    };
    ensure!(
        !premises.is_empty() && evidence.arrivals.count_ones() as usize == premises.len(),
        "missing statement visit"
    );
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
        !extended || (actual && reference(binding.ty)),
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
                    Line::Record(r) => r.hidden.as_ref().map(|(a, b)| (a, b)),
                    Line::Invalid { hidden, .. }
                    | Line::MissingRoot { hidden, .. }
                    | Line::Borrowed { hidden, .. } => hidden.as_ref().map(|(a, b)| (a, b)),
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
        Line::Record(_)
        | Line::MissingRoot { .. }
        | Line::Full(..)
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

// The premises are dense. Their visit numbers need not be.
fn bits(mut arrivals: u64) -> impl Iterator<Item = u64> {
    std::iter::from_fn(move || {
        if arrivals == 0 {
            return None;
        }
        let bit = 1u64 << arrivals.trailing_zeros();
        arrivals ^= bit;
        Some(bit)
    })
}

// Check the assertion in both directions. Every alternative has a
// witness and every arrival explains one of the alternatives.
fn joined(
    b: ColumnName<'_>,
    form: &Join,
    rights: Permissions,
    arrivals: &[&Line],
    evidence: &JointEvidence,
) -> Result<()> {
    let label = b.label;
    let valid = match form {
        Join::MaybeEmpty(name) | Join::Unavailable { name, .. } => {
            let mut occupied = false;
            let mut vacant = false;
            let mut moves = BTreeSet::new();
            let mut on = 0;
            for (bit, line) in bits(evidence.arrivals).zip(arrivals) {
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
                        on |= bit;
                    }
                    _ => bail!("omitted reason for loss"),
                }
            }
            let states = if let Join::Unavailable {
                moves: claim,
                empty,
                ..
            } = form
            {
                evidence.movement(Some(claim), &moves, on) && *empty == vacant
            } else {
                occupied && vacant && evidence.movement(None, &moves, on)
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
    fn movement(&self, claim: Option<&Movement>, lines: &BTreeSet<usize>, vacant: u64) -> bool {
        let Some(m) = claim else {
            return vacant == 0 && lines.is_empty() && self.moved == 0;
        };
        vacant != 0
            && !lines.is_empty()
            && lines.iter().eq(m.lines.iter())
            && m.vacant == vacant
            && vacant & !self.moved == 0
            && self.moved & !self.arrivals == 0
            && m.occurred
                == (Coverage {
                    arrivals: self.arrivals,
                    on: self.moved,
                })
    }

    fn exact(&self, b: ColumnName<'_>, a: &Across, arrivals: &[&Line]) -> Result<()> {
        ensure!(
            b.label == &a.name
                && a.via == self.via
                && a.extension == self.extension
                && a.targets == self.targets,
            "wrong subject, return, extension or set of objects"
        );
        let mut empty = false;
        let mut moved = BTreeSet::new();
        let mut vacant = 0;
        let mut last = BTreeSet::new();
        let mut several = false;
        let mut causes = Vec::new();
        let mut uses = Vec::new();
        let mut needed = false;
        let mut restricted = 0;
        for (i, (bit, l)) in bits(self.arrivals).zip(arrivals).enumerate() {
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
                    vacant |= bit;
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
                        reference(b.base) && name == &a.name,
                        "wrong invalid reference"
                    );
                    if let Some(call) = via {
                        ensure!(
                            call.owners
                                .contains(self.inputs.get(&i).context("missing required input")?),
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
                    let update = matches!(cause, Why::Assignment(_))
                        && self.obstacles.get(&i).is_some_and(|act| {
                            arrivals.iter().enumerate().any(|(j, l)| {
                                self.obstacles
                                    .get(&j)
                                    .is_some_and(|other| other.site == act.site)
                                    && matches!(
                                        l,
                                        Line::Invalid {
                                            cause: Why::Update(_),
                                            ..
                                        }
                                    )
                            })
                        });
                    let mut act = self
                        .obstacles
                        .get(&i)
                        .context("missing first obstacle")?
                        .clone();
                    ensure!(
                        act.owner == *owner
                            && act.through == *through
                            && act.change == *cause
                            && act.line == *line,
                        "wrong action for local loss"
                    );
                    if update {
                        let Why::Assignment(field) = act.change else {
                            unreachable!()
                        };
                        act.change = Why::Update(field);
                    }
                    causes.push(act);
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
                            uses.push((r.access, k, bit));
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
                Line::MissingRoot { moved: None, .. } => empty = true,
                Line::Record(_) | Line::MissingRoot { moved: Some(_), .. } => {}
                Line::Joined(..) => bail!("unexpected conclusion as premise"),
            }
        }
        self.fields(a, arrivals)?;
        ensure!(a.via.is_none() || needed, "unrelated result at join");
        ensure!(
            empty == a.empty
                && self.movement(a.moves.as_ref(), &moved, vacant)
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
                let mut found = 0;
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
                    found |= i;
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
                    need == Some(k.need)
                        && r.coverage
                            == (Coverage {
                                arrivals: self.arrivals,
                                on: found
                            }),
                    "wrong keeper or certainty of a borrow"
                );
                ensure!(
                    support.get_or_insert(found) == &found,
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
            && a.moves.is_some()
            && !a.several
            && a.restrictions.len() == 1
            && a.restrictions[0].access.direct_shared()
            && a.restrictions[0].holders.len() == 1
            && a.restrictions[0].holders[0].need < Need::Lifetime;
        ensure!(a.opposite == complementary, "wrong opposition of arms");
        ensure!(
            causes == a.obstacles.acts && causes.len() == self.obstacles.len(),
            "missing or different first conflict"
        );
        if !causes.is_empty() {
            ensure!(
                a.obstacles.arrivals == self.arrivals,
                "wrong audience for a loss"
            );
        }
        if let Some(e) = &a.extension {
            ensure!(
                e.arrivals == self.arrivals,
                "wrong audience for an extension"
            );
        }
        Ok(())
    }
}
