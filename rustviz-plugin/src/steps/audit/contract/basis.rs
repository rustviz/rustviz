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
mod permissions;
mod visits;
pub(in crate::steps::audit) use visits::Use as NextUse;

struct Basis<'a> {
    f: &'a Function,
    part: visits::Part,
    via: &'a [Choice],
    events: &'a [Event],
    positions: &'a [usize],
    literal: Option<Site>,
}

type Held = BTreeMap<(Id, Id), Vec<(Id, Site)>>;

// Only operations themselves are borrowed. The view has no way to
// look up a suggested answer, even when making the last geometry check.
pub(in crate::steps::audit) struct Facts<'a> {
    /// Number of operands written after the method name at a dot call.
    pub method_arity: BTreeMap<Id, usize>,
    pub first: usize,
    pub entry: usize,
    pub to: Option<usize>,
    pub departure: Option<history::Departure>,
    pub boundaries: Vec<visits::Boundary>,
    pub events: &'a [Event],
    pub positions: &'a [usize],
    pub literal: Option<Site>,
    pub turns: Vec<history::Turn>,
    pub shared: Shared,
    pub gaps: Vec<Gap>,
    pub closes: Vec<Close>,
    pub earlier: Vec<history::StorageEnd>,
    pub leaving: Vec<history::StorageEnd>,
    pub discards: Vec<(Site, Kind)>,
    pub exit: Vec<State>,
    pub destruction: Vec<Option<Id>>,
    // Root first. The last issue is the one that supplied the operand.
    pub paths: BTreeMap<Id, Vec<Id>>,
    // For each (call, issue), all the operands keeping it until return.
    pub held: Held,
    /// Last demand reachable through each keeper for a particular
    /// issue. Two lifetimes can have different continuations.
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
    pub(super) last: BTreeMap<Id, Id>,
    pub(super) value_last: BTreeMap<Id, Id>,
}

impl<'a> Facts<'a> {
    /// A whole straight path starts at entry, exits the
    /// function and contains no decisions. An empty body can
    /// have the same empty list of decisions, but returns to a head.
    pub fn joined(&self) -> bool {
        self.entry != 0 || self.to.is_some() || !self.turns.is_empty()
    }

    /// A visit from the header to no other, without a jump, has
    /// failed the loop's own test. The routes check that each such
    /// visit takes the second arm of this very test.
    pub fn fails(&self, turn: usize) -> bool {
        turn == 0 && self.entry != 0 && self.to.is_none() && self.departure.is_none()
    }

    /// The row of a mark at the entrance to an alternative. The
    /// failed test of a loop resumes at the loop's last row.
    pub fn entrance_row(&self, turn: usize) -> usize {
        let t = &self.turns[turn];
        if self.fails(turn) {
            t.fork.join
        } else {
            t.fork.entrance_row(t.arm)
        }
    }

    /// Operations owing marks on this visit. Keep the original indices
    /// for looking up the actual suppliers, also before this interval.
    pub fn operations(
        &self,
    ) -> impl DoubleEndedIterator<Item = (Id, &'a Event)> + ExactSizeIterator {
        self.events.iter().enumerate().skip(self.first)
    }

    pub(super) fn issues<'b>(&'b self, origin: &'b Origin) -> Result<&'b [Id]> {
        Ok(match origin {
            Origin::Issue(id) => std::slice::from_ref(id),
            Origin::Literal | Origin::Parameter(_) => &[],
            Origin::Result(call) => self
                .shared
                .results
                .get(call)
                .context("missing result issues")?,
        })
    }

    // Use the immediate input loans in event order. An earlier
    // loan may also be necessary, but belongs to the reborrow.
    pub fn result_owners(&self, f: &Function, call: Id) -> Result<Vec<String>> {
        let mut names = vec![];
        let mut seen = BTreeSet::new();
        for &issue in self.issues(&Origin::Result(call))? {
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
        let parts = visits::parts(f, proof)?;
        for (path, part) in proof.iter().zip(&parts) {
            let history::History {
                piece,
                events,
                turns,
                shared,
                gaps,
                closes,
                exit,
            } = &path.value.observed;
            claims.push((turns, shared, gaps, closes, exit, piece));
            walks.push(Basis {
                part: *part,
                f,
                via: &path.via,
                events,
                positions: &path.value.positions,
                literal: path.value.literal,
            });
        }
        let mut visits = Vec::new();
        let mut extra = Vec::new();
        for w in &walks {
            let parent = w.part.parent.map(|index| &visits[index]);
            let (facts, mut extensions) = w
                .derive(file, &walks, program, parent)
                .with_context(|| format!("entry {}, word {}", w.part.entry, visits.len()))?;
            if let Some(prev) = w.part.parent {
                extensions.resume(&extra[prev], f, &facts);
            }
            visits.push(facts);
            extra.push(extensions);
        }
        family::intersect(&mut visits)?;
        if f.iteration.is_some() {
            visits::destinations(f, &visits)?;
            visits::uses(f, &mut visits, &parts)?;
        }
        edits::verify(file, &mut visits, &parts, &extra)?;
        let mut discarded = BTreeMap::new();
        for (facts, (turns, shared, gaps, closes, exit, piece)) in visits.iter().zip(claims) {
            if let Some(p) = piece {
                visits::compare(facts, p)?;
            }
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
                } else if got.ends != shared.ends {
                    "wrong last demand"
                } else if got.suspended != shared.suspended {
                    "wrong debt on a loop edge"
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
        let i = self
            .turns
            .iter()
            .position(|t| (t.start, t.fork.test.end) == when)
            .context("missing arm at end of demand")?;
        Ok((self.entrance_row(i), Some(&self.turns[i])))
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
            _ => bail!("not a final demand"),
        }
    }

    // The initializer inspection precedes every use by name. If it
    // is the last use, no later written occurrence can be owed.
    pub fn named_after(&self, receipt: Id, at: Id) -> bool {
        self.shared
            .suspended
            .values()
            .flatten()
            .any(|d| d.receipt == Some(receipt) && !d.uses.is_empty())
            || self.last.get(&receipt).is_some_and(|&k| {
                k > at && !matches!(self.events[k].action, Action::Inspect { .. })
            })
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
        program: &declarations::Program,
        parent: Option<&Facts<'_>>,
    ) -> Result<(Facts<'a>, edits::Extra)> {
        let blocks::Syntax {
            method_arity,
            departure,
            turns,
            closes,
            breaks,
            boundaries,
            mut forwarded,
            discards,
            mut recipients,
            mut slices,
        } = self.syntax(file, program)?;
        if let Some(p) = parent {
            for (&id, &dest) in &p.recipients {
                ensure!(
                    id < self.part.first && recipients.insert(id, dest).is_none(),
                    "overlapping reference result"
                );
            }
            for &id in &p.shared.slices {
                ensure!(
                    id < self.part.first && slices.insert(id),
                    "overlapping conversion"
                );
            }
            for (&id, steps) in &p.shared.forwarded {
                ensure!(
                    id < self.part.first && forwarded.insert(id, steps.clone()).is_none(),
                    "overlapping forwarded operands"
                );
            }
        }
        let mut sources = self.sources()?;
        ensure!(
            recipients.keys().eq(sources.results.keys()),
            "reference result without a written destination"
        );
        let destruction = self.departures(&closes, &sources.exit, departure)?;
        let contents::Objects {
            contents,
            writable,
            targets,
        } = self.objects(&sources, &forwarded)?;
        // Recover the token for each instance from the independently
        // read blocks and the checked jump. Costs in a prefix remain
        // evidence, never another payment by this visit.
        let earlier: Vec<_> = parent
            .into_iter()
            .flat_map(|p| p.earlier.iter().chain(&p.leaving))
            .copied()
            .collect();
        let mut leaving = Vec::new();
        for c in &closes {
            if c.slots.is_empty() {
                continue;
            }
            let token = match departure {
                Some(d)
                    if c.block.start > d.target.start
                        && c.block.start < d.site.start
                        && c.block.end >= d.site.end =>
                {
                    ensure!(
                        (d.first..=d.end).contains(&c.cut),
                        "storage outside transfer"
                    );
                    d.site
                }
                _ => end_token(file, c.block, "}")?,
            };
            leaving.extend(c.slots.iter().map(|&slot| history::StorageEnd {
                slot,
                cut: c.cut,
                token,
            }));
        }
        let barriers = self.conflicts(&mut sources, &closes, &earlier)?;
        if let Some(p) = parent {
            for (&k, r) in sources.references.range_mut(..self.part.first) {
                if self.f.bindings[r.slot].scope != self.f.body.block {
                    let prior = p
                        .shared
                        .references
                        .get(&k)
                        .context("missing prior receipt")?;
                    r.conflicts.clone_from(&prior.conflicts);
                    r.lost = prior.lost;
                    r.ancestor = prior.ancestor;
                }
            }
        }
        let future = self.future(peers)?;
        let later = self.later(&turns, peers, &sources)?;
        let (all, caller_bound) = family::ancestors(self.f, peers, &sources)?;
        let chains::Coverage {
            arguments,
            held,
            mut ends,
            keepers,
            through: through_use,
            spans,
        } = self.coverage(&sources, &turns, &later, &all, &recipients, &future, parent)?;
        let suspended = self.crossing(&mut ends, &keepers, &turns, &future, parent)?;
        let gaps = self.gaps(file, &breaks, &sources, &keepers, &earlier)?;
        let (sites, extra): (Vec<_>, Vec<_>) = boundaries.into_iter().unzip();
        let boundaries = sites
            .into_iter()
            .zip(self.gaps(file, &extra, &sources, &keepers, &earlier)?)
            .map(|(before, gap)| visits::Boundary {
                before,
                gap,
                needs: BTreeMap::new(),
            })
            .collect();
        let at_reservation = self.reservations(&sources, &turns, &ends, &arguments, &keepers)?;
        let at_retirement = self.retirements(&sources, &turns, &ends, &keepers, &suspended)?;
        let carried = later
            .iter()
            .filter_map(|(&id, edge)| {
                let r = sources.references.get(&id)?;
                (!sources.obligations(r).is_empty()).then_some((id, edge.turn))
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
                first: self.part.first,
                entry: self.part.entry,
                to: self.part.to,
                departure,
                boundaries,
                events: self.events,
                positions: self.positions,
                turns,
                literal: self.literal,
                gaps,
                discards,
                closes,
                earlier,
                leaving,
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
                targets,
                returned_by,
                recipients,
                shared: Shared {
                    caller_bound,
                    slices,
                    returned,
                    results,
                    contributing,
                    references,
                    loans,
                    forwarded,
                    suspended,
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

impl Facts<'_> {
    pub fn storage_end(&self, slot: Slot, issue: Id) -> Result<&history::StorageEnd> {
        self.earlier
            .iter()
            .chain(&self.leaving)
            .find(|e| e.slot == slot && issue < e.cut)
            .context("unrecorded close")
    }

    pub fn prior_loss(&self, held: Id, cause: history::Loss) -> bool {
        match cause {
            history::Loss::Close(s) => self.earlier.iter().any(|e| e.slot == s && held < e.cut),
            _ => cause.before(self.first),
        }
    }
}
