//! The boundary between the two readings and the page reader.
//!
//! Basis admits operations, their source positions and the typed
//! program. No end, answer, cut or even list of loans crosses it.
//! Build the record used for the picture from this basis alone.
//! Compare with the walk here, including answers with no visible ink.
use super::*;
use crate::steps::{
    paths::{Choice, Paths},
    replay::Proof,
};
use history::{
    Answer, Close, Contents, Demand, Event, Forward, Gap, Loan, LoanEnd, Reference, Shared,
    Through, Waiting,
};

mod blocks;
mod chains;
mod conflicts;
mod contents;
mod coverage;
mod declarations;
pub(in crate::steps::audit) use declarations::Program;
mod edits;
mod family;
mod intervals;
mod permissions;
mod positions;

struct Basis<'a> {
    f: &'a Function,
    via: &'a [Choice],
    events: &'a [Event],
    positions: &'a [usize],
    literal: Option<Site>,
    constants: BTreeSet<Site>,
}

type Held = BTreeMap<(Id, Id), Vec<(Id, Site)>>;

// Only operations themselves are borrowed. The view has no way to
// look up a suggested answer, even when making the last geometry check.
pub(in crate::steps::audit) struct Facts<'a> {
    /// Number of operands written after the method name at a dot call.
    pub method_arity: BTreeMap<Id, usize>,
    pub events: &'a [Event],
    pub positions: &'a [usize],
    pub literal: Option<Site>,
    pub constants: BTreeSet<Site>,
    pub turns: Vec<history::Turn>,
    pub shared: Shared,
    pub gaps: Vec<Gap>,
    pub closes: Vec<Close>,
    pub discards: Vec<(Site, Kind)>,
    pub exit: Vec<State>,
    pub destruction: Vec<Option<Id>>,
    // Root first. The last issue is the one that supplied the operand.
    pub paths: BTreeMap<Id, Vec<Id>>,
    // For each (call, issue), all the operands keeping it until return.
    pub held: Held,
    pub through_use: BTreeMap<(Id, Holder), family::When>,
    pub indirect: BTreeMap<Id, (Pointee, Vec<Site>)>,
    pub barriers: BTreeSet<Id>,
    pub saved: BTreeSet<Id>,
    pub targets: BTreeMap<Id, Slot>,
    /// Which returned reference supplies this reborrow?
    pub returned_by: BTreeMap<Id, Id>,
    /// Consumer of each reference result in the written expression.
    /// None records a discarded result, even when there is no drop.
    pub recipients: BTreeMap<Id, Option<Id>>,
    /// Consumer of a reference read through an element address.
    pub readings: BTreeMap<Id, Option<Id>>,
    /// Written owner, keyed by its particular producing operation.
    pub lent: BTreeMap<Id, Site>,
    pub(super) last: BTreeMap<Id, Id>,
    pub(super) value_last: BTreeMap<Id, Id>,
    pub weakened: BTreeSet<Id>,
}

impl<'a> Facts<'a> {
    // The reservation itself is visible. A later use of its result
    // keeps an active mutable loan, including for an immutable result.
    pub(super) fn phase(&self, mut access: history::Access, issue: Id, cut: Id) -> history::Access {
        if access.kind == BorrowKind::Reserved && self.shared.arguments[&issue].call < cut {
            access.kind = BorrowKind::Mutable;
        }
        access
    }
    pub(super) fn issues<'b>(&'b self, origin: &'b Origin) -> Result<&'b [Id]> {
        Ok(match origin {
            Origin::Issue(id) => std::slice::from_ref(id),
            Origin::Literal | Origin::Parameter(_) | Origin::Element(_) => &[],
            Origin::Result(call) => self
                .shared
                .results
                .get(call)
                .context("missing result issues")?,
        })
    }

    // Immediate inputs and opened positions live at this
    // delivery. A region can also contain earlier or later issues.
    pub fn result_loans(&self, call: Id) -> Result<BTreeSet<Id>> {
        let mut loans = self
            .shared
            .opened
            .get(&call)
            .into_iter()
            .flatten()
            .copied()
            .take_while(|&k| k < call)
            .collect::<BTreeSet<_>>();
        for end in &self.shared.ends {
            if end.at(&self.turns) < family::operation(call) {
                loans.remove(&end.issue);
            }
        }
        loans.extend(self.issues(&Origin::Result(call))?);
        Ok(loans)
    }

    pub fn result_owners(
        &self,
        f: &Function,
        call: Id,
        page: Option<&Contract>,
    ) -> Result<Vec<String>> {
        let mut names = vec![];
        let mut seen = BTreeSet::new();
        for issue in self.result_loans(call)? {
            if let Action::Lend { .. } = self.events[issue].action {
                let c = page.context("fresh loan in a stored result")?;
                let (source, access) = c.issued[&issue];
                ensure!(
                    !access.through && seen.insert((source.slot, false)),
                    "reused temporary"
                );
                names.push(c.columns[source.slot].label.clone());
                continue;
            }
            let Action::Borrow { source, access, .. } = self.events[issue].action else {
                bail!("missing result input")
            };
            if seen.insert((source.slot, access.through)) {
                names.push(crate::steps::audit::borrowed_name(
                    &f.bindings[source.slot].label,
                    access.through,
                ));
            }
        }
        Ok(names)
    }

    #[cfg(test)]
    pub fn check(
        tcx: rustc_middle::ty::TyCtxt<'_>,
        def: rustc_hir::def_id::LocalDefId,
        file: &crate::steps::file::File,
        f: &'a Function,
        proof: &'a Paths<Proof>,
    ) -> Result<Vec<Self>> {
        let program = Program::read(tcx, file, def, f)?;
        Self::reconstruct(file, f, proof, &program)
    }

    pub fn reconstruct(
        file: &File,
        f: &'a Function,
        proof: &'a Paths<Proof>,
        program: &Program,
    ) -> Result<Vec<Self>> {
        // Exhaustive on purpose. A candidate word is a premise,
        // subject to a complete check by projection in blocks.
        let mut claims = Vec::new();
        let mut walks = Vec::new();
        for path in proof.iter() {
            let history::History {
                events,
                turns,
                shared,
                gaps,
                closes,
                exit,
            } = &path.value.observed;
            claims.push((turns, shared, gaps, closes, exit));
            walks.push(Basis {
                f,
                via: &path.via,
                events,
                positions: &path.value.positions,
                literal: path.value.literal,
                constants: path
                    .value
                    .addresses
                    .iter()
                    .filter_map(|(site, steps)| {
                        let root = steps.last()?;
                        (root.product.is_some() && root.site != *site).then_some(*site)
                    })
                    .collect(),
            });
        }
        let mut bindings = positions::Bindings::default();
        let mut plans = Vec::with_capacity(walks.len());
        for w in &walks {
            let syntax = w.syntax(file, program)?;
            let requirements = w.requirements(&syntax.forwarded, &mut bindings)?;
            plans.push((syntax, requirements));
        }
        let (mut visits, extra): (Vec<_>, Vec<_>) = walks
            .iter()
            .zip(plans)
            .map(|(w, (syntax, requirements))| {
                w.derive(file, &walks, syntax, requirements, &bindings)
            })
            .collect::<Result<Vec<_>>>()?
            .into_iter()
            .unzip();
        family::intersect(&mut visits)?;
        edits::verify(file, &mut visits, &extra)?;
        let mut discarded = BTreeMap::new();
        for (facts, (turns, shared, gaps, closes, exit)) in visits.iter().zip(claims) {
            if facts.turns != *turns {
                for (t, claimed) in facts.turns.iter().zip(turns) {
                    ensure!(
                        t.fork.join == claimed.fork.join
                            && t.fork.test.last == claimed.fork.test.last,
                        "wrong split or join date"
                    );
                }
                bail!("wrong dispatch, selected body or control cut");
            }
            for pair in &facts.discards {
                if let Some(previous) = discarded.insert((pair.0.end, pair.0.start), pair) {
                    ensure!(previous == pair, "different results at one semicolon");
                }
            }
            ensure!(facts.closes == *closes, "wrong block close");
            ensure!(facts.exit == *exit, "wrong exit state");
            if facts.shared != *shared {
                let got = &facts.shared;
                let reason = if got.results != shared.results {
                    "wrong issues required by a result"
                } else if got.opened != shared.opened {
                    "wrong stored loans reaching a result"
                } else if got.contributing != shared.contributing {
                    "wrong operands contributing to result"
                } else if got.slices != shared.slices {
                    "wrong slice adjustments"
                } else if got.returned != shared.returned {
                    if matches!(f.result, Kind::Shared(_)) {
                        "wrong shared return"
                    } else {
                        "wrong mutable return"
                    }
                } else if got.references != shared.references {
                    "wrong reference or first obstacle"
                } else if got.loans != shared.loans {
                    "wrong loan ancestry"
                } else if got.forwarded != shared.forwarded {
                    "wrong or missing final reborrow"
                } else if got.arguments != shared.arguments {
                    "wrong held operands"
                } else if got.enclosed != shared.enclosed {
                    "wrong lifetime requirements"
                } else if got.blocked != shared.blocked {
                    "wrong lifetime obstruction"
                } else if got.ends != shared.ends {
                    "wrong last demand"
                } else if got.carried != shared.carried {
                    "wrong needs at dispatch"
                } else if got.at_reservation != shared.at_reservation {
                    "incomplete group of readers at reservation"
                } else if got.at_retirement != shared.at_retirement {
                    "wrong demands at storage death"
                } else if got.caller_bound != shared.caller_bound {
                    "wrong lifetime bound on a replacement"
                } else if got.contents != shared.contents {
                    "wrong current contents"
                } else {
                    "wrong mutable arguments"
                };
                bail!(reason)
            }
            ensure!(
                facts.gaps.len() == gaps.len(),
                "missing or extra statement break"
            );
            for (g, alleged) in facts.gaps.iter().zip(gaps) {
                if g != alleged {
                    let why = if g
                        .slots
                        .iter()
                        .zip(&alleged.slots)
                        .any(|(a, b)| a.invalid != b.invalid)
                    {
                        " (wrong cause or date of expiry)"
                    } else {
                        ""
                    };
                    bail!("wrong permissions at break on L{}{why}", g.first);
                }
            }
        }
        ensure!(
            discarded.values().copied().eq(&f.discards),
            "wrong discard statements"
        );
        contents::joint(file, f, &mut visits)?;
        Ok(visits)
    }

    // A keeper's last requirement can fall between operations.
    // A cut alone cannot select the right one of two empty arms.
    pub(super) fn date(&self, when: family::When) -> Result<(usize, Option<&history::Turn>)> {
        if when.1 == usize::MAX {
            return Ok((self.end(when.0)?, None));
        }
        let t = self
            .turns
            .iter()
            .find(|t| (t.start, t.fork.test.end) == when)
            .context("missing arm at end of demand")?;
        Ok((
            t.fork.arms[t.arm]
                .body
                .map_or(t.fork.test.last, |b| b.first),
            Some(t),
        ))
    }

    // The event stream identifies installed values independently of
    // the page. A reference to a collection can have two sources of
    // conflict. The first one for the installation wins.
    pub fn installations(
        &self,
    ) -> impl DoubleEndedIterator<Item = (Id, Slot, Option<(Id, Loss)>)> + '_ {
        self.events.iter().enumerate().filter_map(|(receipt, e)| {
            let slot = match e.action {
                Action::Enter { slot } => slot,
                Action::Write { target, .. } => target.slot,
                _ => return None,
            };
            let r = self.shared.references.get(&receipt);
            if r.is_none() && !self.shared.enclosed.contains_key(&receipt) {
                return None;
            }
            let obstacle = match self.shared.blocked.get(&receipt) {
                Some(b) => Some((b.issue, b.bridge.map_or(b.cause, Loss::Replace))),
                None => r.and_then(|r| Some((r.obstacle()?, r.lost?))),
            };
            Some((receipt, slot, obstacle))
        })
    }

    pub fn obstacles(&self, slot: Slot) -> impl Iterator<Item = (Id, Loss)> + '_ {
        self.installations()
            .filter_map(move |(_, s, loss)| if slot == s { loss } else { None })
    }
    // Ends come from the complete connected component of each issue.
    // All keepers in that component share the answer.
    pub fn loan_end(&self, issue: Id) -> Result<&LoanEnd> {
        self.shared
            .ends
            .iter()
            .find(|e| e.issue == issue)
            .context("undated issue")
    }

    pub(super) fn carries(&self, receipt: Id, issue: Id) -> Result<bool> {
        if let Some(r) = self.shared.references.get(&receipt) {
            for head in self.issues(&r.origin)? {
                if self
                    .paths
                    .get(head)
                    .context("missing issue path")?
                    .contains(&issue)
                {
                    return Ok(true);
                }
            }
        }
        Ok(self
            .shared
            .enclosed
            .get(&receipt)
            .is_some_and(|p| p.issues.contains(&issue)))
    }

    pub fn moved(&self, id: Id) -> Result<usize> {
        let Action::Read {
            source,
            mode: history::Mode::Move,
            ..
        } = self.events[id].action
        else {
            bail!("missing move")
        };
        Ok(source.token.first)
    }

    // One source of both the last-use date and the terminal link.
    // Copying an element ends at ']', even inside a group. Inspection
    // of a reference reaches the end of the complete initializer.
    pub fn operand(&self, id: Id) -> Result<Site> {
        match self.events[id].action {
            Action::Inspect { receipt, .. } => match self.events[receipt].action {
                Action::Write { rhs, .. } => Ok(rhs),
                _ => bail!("missing initializer"),
            },
            Action::Write {
                input: Input::From(call),
                ..
            } if self.shared.results.contains_key(&call)
                && !self.shared.references.contains_key(&id) =>
            {
                let Action::Call { path, .. } = self.events[call].action else {
                    bail!("missing element")
                };
                Ok(path)
            }
            Action::Store { rhs, .. } | Action::Write { rhs, .. } => Ok(rhs),
            _ => bail!("not a receipt or inspection"),
        }
    }

    pub fn end(&self, id: Id) -> Result<usize> {
        let event = self.events.get(id).context("missing final use")?;
        match event.action {
            Action::Read { source, .. } | Action::Mention { source, .. } => Ok(source.token.first),
            Action::Inspect { .. } | Action::Write { .. } | Action::Store { .. } => {
                Ok(self.operand(id)?.last)
            }
            Action::Load {
                implicit: false, ..
            }
            | Action::Retire { .. }
            | Action::Complete { .. } => Ok(event.row),
            Action::InspectResult { .. }
            | Action::Build { .. }
            | Action::Compute {
                operator: history::Operator::CopyElement,
                ..
            }
            | Action::Borrow { .. } => Ok(event.row),
            _ => bail!("not a final demand"),
        }
    }

    // The initializer inspection precedes every use by name. If it
    // is the last use, no later written occurrence can be owed.
    pub fn named_after(&self, receipt: Id, at: Id) -> bool {
        self.last
            .get(&receipt)
            .is_some_and(|&k| k > at && !matches!(self.events[k].action, Action::Inspect { .. }))
            || self
                .shared
                .carried
                .get(&receipt)
                .is_some_and(|&n| self.turns[n].start > at)
    }
}

impl<'a> Basis<'a> {
    fn derive(
        &self,
        file: &File,
        peers: &[Basis<'_>],
        syntax: blocks::Syntax,
        requirements: positions::Requirements,
        bindings: &positions::Bindings,
    ) -> Result<(Facts<'a>, edits::Extra)> {
        let blocks::Syntax {
            method_arity,
            turns,
            closes,
            breaks,
            forwarded,
            discards,
            recipients,
            readings,
            lent,
            slices,
        } = syntax;
        let mut sources = self.sources()?;
        ensure!(
            recipients.keys().eq(sources.results.keys()),
            "reference result without a written destination"
        );
        let destruction = self.departures(&closes, &sources.exit)?;
        let contents::Objects {
            contents,
            writable,
            targets,
            weakened,
        } = self.objects(&sources, &forwarded)?;
        let barriers = self.conflicts(&mut sources, &closes)?;
        let opened = requirements.opened(&sources, bindings);
        let positions = requirements.positions(&sources, bindings)?;
        let later = self.later(&turns, peers, &sources, &positions)?;
        let (all, caller_bound) = family::ancestors(self.f, peers, &mut sources)?;
        let chains::Coverage {
            arguments,
            held,
            through: through_use,
            ends,
            keepers,
            spans,
        } = self.coverage(&sources, &turns, &later, &all, &positions)?;
        let (enclosed, blocked) =
            self.obstructions(&sources, &turns, &ends, positions, &barriers, &closes)?;
        let gaps = self.gaps(
            file, &breaks, &closes, &sources, &keepers, &blocked, &arguments,
        )?;
        let at_reservation =
            self.reservations(&sources, &turns, &ends, &arguments, &enclosed, &keepers)?;
        let at_retirement = self.retirements(&sources, &turns, &ends, &keepers)?;
        let carried = later
            .iter()
            .filter_map(|(&id, edge)| {
                (sources
                    .references
                    .get(&id)
                    .is_some_and(|r| !sources.obligations(r).is_empty())
                    || enclosed.contains_key(&id))
                .then_some((id, edge.turn))
            })
            .collect();
        let chains::Sources {
            references,
            loans,
            paths,
            returned,
            results,
            contributing,
            returned_by,
            last,
            value_last,
            exit,
            ..
        } = sources;
        Ok((
            Facts {
                method_arity,
                events: self.events,
                positions: self.positions,
                turns,
                literal: self.literal,
                constants: self.constants.clone(),
                gaps,
                discards,
                closes,
                exit,
                destruction,
                paths,
                held,
                through_use,
                last,
                value_last,
                indirect: BTreeMap::new(),
                barriers: BTreeSet::new(),
                saved: BTreeSet::new(),
                weakened,
                targets,
                returned_by,
                recipients,
                readings,
                lent,
                shared: Shared {
                    caller_bound,
                    slices,
                    returned,
                    results,
                    opened,
                    contributing,
                    references,
                    enclosed,
                    blocked,
                    loans,
                    forwarded,
                    ends,
                    carried,
                    arguments,
                    at_reservation,
                    at_retirement,
                    contents,
                    writable,
                },
            },
            edits::Extra {
                all,
                barriers,
                spans,
            },
        ))
    }
}
