//! The boundary between the two readings and the page reader.
//!
//! Basis admits operations, their source positions and the typed
//! program. No end, answer, cut or even list of loans crosses it.
//! Build the record used for the picture from this basis alone.
//! Compare with the walk here, including answers with no visible ink.
use super::*;
use crate::steps::replay::Proof;
use history::{
    Answer, Close, Contents, Demand, Event, Forward, Gap, Loan, LoanEnd, Reference, Shared,
    Through, Waiting,
};

mod blocks;
mod chains;
mod conflicts;
mod contents;
mod intervals;
mod permissions;
mod positions;

struct Basis<'a> {
    f: &'a Function,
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
    pub shared: Shared,
    pub gaps: Vec<Gap>,
    pub closes: Vec<Close>,
    pub discards: Vec<Site>,
    pub exit: Vec<State>,
    // Root first. The last issue is the one that supplied the operand.
    pub paths: BTreeMap<Id, Vec<Id>>,
    // For each (call, issue), all the operands keeping it until return.
    pub held: Held,
    /// Last use through each keeper, including what it passes on.
    /// A keeper gets one date across *all* its columns.
    through_use: BTreeMap<Holder, Id>,
    /// When products occur, one and the same holder can contribute
    /// to several distinct connected components.
    component: BTreeMap<Id, Id>,
    pub indirect: BTreeMap<Id, (Pointee, Option<Site>)>,
    pub targets: BTreeMap<Id, Slot>,
    pub weakened: BTreeSet<Id>,
    last: BTreeMap<Id, Id>,
    next_write: BTreeMap<Id, Id>,
}

impl<'a> Facts<'a> {
    pub fn check(file: &File, f: &'a Function, proof: &'a Proof) -> Result<Self> {
        // Deliberately exhaustive, as are the constructors below. A
        // new field needs an explicit choice of premise or derivation.
        let history::History {
            events,
            shared,
            gaps,
            closes,
            exit,
        } = &proof.observed;
        let basis = Basis {
            f,
            events,
            positions: &proof.positions,
            literal: proof.literal,
        };
        let facts = basis.derive(file)?;
        ensure!(facts.discards == f.discards, "wrong discard statements");
        ensure!(facts.closes == *closes, "wrong block close");
        ensure!(facts.exit == *exit, "wrong exit state");
        if facts.shared != *shared {
            let got = &facts.shared;
            let reason = if got.references != shared.references {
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
            ensure!(g == alleged, "wrong permissions at break on L{}", g.first);
        }
        Ok(facts)
    }

    pub fn obstacles(&self, slot: Slot) -> impl Iterator<Item = (Id, Loss)> + '_ {
        let lost = self
            .shared
            .references
            .values()
            .filter(move |r| r.slot == slot)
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
    pub fn date(&self, d: &Demand) -> Option<Id> {
        self.component
            .get(&d.issue)
            .or_else(|| self.through_use.get(&d.by))
            .copied()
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
    }
}

impl<'a> Basis<'a> {
    fn derive(&self, file: &File) -> Result<Facts<'a>> {
        let blocks::Syntax {
            closes,
            breaks,
            forwarded,
            discards,
        } = self.syntax(file)?;
        let mut sources = self.sources()?;
        let contents::Objects {
            contents,
            writable,
            indirect,
            targets,
            weakened,
        } = self.objects(&sources, &forwarded)?;
        let hits = self.conflicts(&mut sources, &closes)?;
        let positions = self.positions(&sources, &forwarded)?;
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
        } = self.coverage(&sources, positions, &hits, &closes)?;
        let through_use = self.through_use(&sources, &arguments)?;
        let gaps = self.gaps(&breaks, &sources, &keepers, &blocked)?;
        let at_reservation = self.reservations(&sources, &ends, &arguments, &enclosed)?;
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
            last,
            exit,
            ..
        } = sources;
        Ok(Facts {
            events: self.events,
            literal: self.literal,
            gaps,
            discards,
            closes,
            exit,
            paths,
            held,
            through_use,
            component,
            last,
            next_write,
            indirect,
            targets,
            weakened,
            shared: Shared {
                references,
                loans,
                enclosed,
                blocked,
                forwarded,
                ends,
                arguments,
                at_reservation,
                contents,
                writable,
            },
        })
    }
}
