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
mod declarations;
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
}

type Held = BTreeMap<(Id, Id), Vec<(Id, Site)>>;

// Only operations themselves are borrowed. The view has no way to
// look up a suggested answer, even when making the last geometry check.
pub(in crate::steps::audit) struct Facts<'a> {
    pub events: &'a [Event],
    pub literal: Option<Site>,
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
    /// Last use through each keeper, including what it passes on.
    /// A keeper gets one date across *all* its columns.
    pub through_use: BTreeMap<Holder, family::When>,
    /// When products occur, one and the same holder can contribute
    /// to several distinct connected components.
    component: BTreeMap<Id, family::When>,
    pub indirect: BTreeMap<Id, (Pointee, Option<Site>)>,
    pub targets: BTreeMap<Id, Slot>,
    /// Which returned reference supplies this reborrow?
    pub returned_by: BTreeMap<Id, Id>,
    /// Consumer of each reference result in the written expression.
    /// None records a discarded result, even when there is no drop.
    pub recipients: BTreeMap<Id, Option<Id>>,
    pub(super) last: BTreeMap<Id, Id>,
    pub weakened: BTreeSet<Id>,
    next_write: BTreeMap<Id, Id>,
}

impl<'a> Facts<'a> {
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

    pub fn check(
        tcx: rustc_middle::ty::TyCtxt<'_>,
        def: rustc_hir::def_id::LocalDefId,
        file: &File,
        f: &'a Function,
        proof: &'a Paths<Proof>,
    ) -> Result<Vec<Self>> {
        // Exhaustive on purpose. A candidate word is a premise,
        // subject to a complete check by projection in blocks.
        let program = declarations::Program::read(tcx, file, def, f)?;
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
            });
        }
        let mut visits = walks
            .iter()
            .map(|w| w.derive(file, &walks, &program))
            .collect::<Result<Vec<_>>>()?;
        family::intersect(&mut visits)?;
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
                if let Some(previous) = discarded.insert(pair.0.end, pair) {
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
                    "wrong mutable return"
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
        Ok(visits)
    }

    // A keeper's last requirement can fall between operations.
    // A cut alone cannot select the right one of two empty arms.
    pub(super) fn date(&self, when: family::When) -> Result<(usize, Option<&history::Turn>)> {
        if when.1 == usize::MAX {
            let event = self.events.get(when.0).context("missing final use")?;
            return Ok((event.row, None));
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

    pub fn obstacles(&self, slot: Slot) -> impl Iterator<Item = (Id, Loss)> + '_ {
        let lost = self
            .shared
            .references
            .iter()
            .filter_map(move |(id, r)| {
                (r.slot == slot && !self.shared.blocked.contains_key(id)).then_some(r)
            })
            .filter_map(|r| Some((r.obstacle()?, r.lost?)));
        let barriers=self.shared.blocked.iter().filter_map(move |(&receipt,b)| {
            if !matches!(self.events[receipt].action,Action::Enter{slot:s} if s==slot)
                && !matches!(self.events[receipt].action,Action::Write{target,..} if target.slot==slot) {
                return None;
            }
            Some((b.issue,match b.bridge { Some(k)=>Loss::Replace(k), None=>b.cause }))
        });
        lost.chain(barriers)
    }
    pub fn keeper_date(&self, d: &Demand) -> Option<family::When> {
        self.component
            .get(&d.issue)
            .copied()
            .or_else(|| self.through_use.get(&d.by).copied())
    }

    // No name can refer to the value past this use. A later
    // occupant of the slot bars an unqualified last-use claim.
    pub fn release_date(&self, receipt: Id, at: Id) -> Result<crate::steps::words::ReleaseDate> {
        use crate::steps::words::ReleaseDate;
        ensure!(
            self.last.get(&receipt).copied().unwrap_or(receipt) == at,
            "wrong last access to receipt"
        );
        Ok(match self.next_write.get(&receipt) {
            Some(&next) => {
                ensure!(at < next, "last access after replacement");
                ReleaseDate::NextWrite(self.events[next].row)
            }
            None => ReleaseDate::LastUse(self.events[at].row),
        })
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
        program: &declarations::Program,
    ) -> Result<Facts<'a>> {
        let blocks::Syntax {
            turns,
            closes,
            breaks,
            forwarded,
            discards,
            recipients,
            slices,
        } = self.syntax(file, program)?;
        let mut sources = self.sources()?;
        ensure!(
            recipients.keys().eq(sources.results.keys()),
            "reference result without a written destination"
        );
        let destruction = self.departures(&closes, &sources.exit)?;
        let contents::Objects {
            contents,
            writable,
            indirect,
            targets,
            weakened,
        } = self.objects(&sources, &forwarded)?;
        let hits = self.conflicts(&mut sources, &closes)?;
        let positions = self.positions(&sources, &forwarded)?;
        let later = self.later(&turns, peers, &sources, &positions)?;
        let chains::Coverage {
            arguments,
            held,
            ends,
            keepers,
            products:
                intervals::Products {
                    enclosed,
                    blocked,
                    dates: component,
                },
        } = self.coverage(&sources, &turns, &later, positions, &hits, &closes)?;
        let through_use = self.through_use(&sources, &arguments, &later)?;
        let gaps = self.gaps(file, &breaks, &sources, &keepers, &blocked)?;
        let at_reservation = self.reservations(&sources, &turns, &ends, &arguments, &enclosed)?;
        let mut next_write = BTreeMap::new();
        for states in &sources.changes {
            let mut next = None;
            for &(_, state) in states.iter().rev() {
                if let State::Full(k) = state {
                    if let Some(later) = next.replace(k) {
                        next_write.insert(k, later);
                    }
                }
            }
        }
        let chains::Sources {
            references,
            loans,
            paths,
            returned,
            results,
            contributing,
            returned_by,
            last,
            exit,
            ..
        } = sources;
        Ok(Facts {
            events: self.events,
            turns,
            literal: self.literal,
            gaps,
            discards,
            closes,
            exit,
            destruction,
            paths,
            held,
            through_use,
            component,
            last,
            next_write,
            indirect,
            targets,
            weakened,
            returned_by,
            recipients,
            shared: Shared {
                slices,
                returned,
                results,
                contributing,
                references,
                loans,
                enclosed,
                blocked,
                forwarded,
                ends,
                carried: later.iter().map(|(&id, edge)| (id, edge.turn)).collect(),
                arguments,
                at_reservation,
                contents,
                writable,
            },
        })
    }
}
