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
mod members;
mod permissions;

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
    pub f: &'a Function,
    pub events: &'a [Event],
    pub literal: Option<Site>,
    pub shared: Shared,
    pub gaps: Vec<Gap>,
    pub closes: Vec<Close>,
    pub discards: Vec<Site>,
    pub exit: Vec<State>,
    pub parts: history::Parts,
    pub restored: BTreeSet<Id>,
    /// Which old receipt at each overlapping address does a replacement invalidate?
    pub displaced: BTreeMap<(Id, history::Subject), Id>,
    // Root first. The last issue is the one that supplied the operand.
    pub paths: BTreeMap<Id, Vec<Id>>,
    // For each (call, issue), all the operands keeping it until return.
    pub held: Held,
    /// Last use through each keeper, including what it passes on.
    /// A keeper gets one date across *all* its columns.
    pub through_use: BTreeMap<Holder, Id>,
    pub indirect: BTreeMap<Id, (Pointee, Option<Site>)>,
    pub referents: BTreeMap<Id, (Referent, Vec<Site>)>,
    last: BTreeMap<Id, Id>,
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
            parts,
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
        ensure!(
            facts.parts == *parts,
            "wrong remainder, field drop or field exit"
        );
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
            } else if got.ends != shared.ends {
                "wrong last demand"
            } else if got.at_reservation != shared.at_reservation {
                "incomplete group of readers at reservation"
            } else if got.targets != shared.targets {
                "wrong address reached by a pointer"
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
        let (children, parts) = self.members()?;
        let mut restored = BTreeSet::new();
        for (i, e) in self.events.iter().enumerate() {
            if let Action::WriteField { target, field, .. } = &e.action {
                let family = &children[target.slot];
                let old = family
                    .get(field.index)
                    .context("missing restored member")?
                    .before(i)?;
                if matches!(old, State::Moved(_) | State::Partial(_))
                    && parts
                        .remaining
                        .get(&i)
                        .context("no balance after field store")?
                        .len()
                        == family.len()
                {
                    restored.insert(i);
                }
            }
        }
        let mut sources = self.sources(&children)?;
        let contents::Objects {
            contents,
            writable,
            indirect,
            referents,
            targets,
        } = self.objects(&sources, &forwarded, &children)?;
        self.conflicts(&mut sources, &closes)?;
        let chains::Coverage {
            arguments,
            held,
            ends,
            keepers,
        } = self.coverage(&sources)?;
        let through_use = self.through_use(&sources, &arguments)?;
        let gaps = self.gaps(&breaks, &sources, &keepers, &children)?;
        let at_reservation = self.reservations(&sources, &ends, &arguments, &children)?;
        let chains::Sources {
            references,
            loans,
            paths,
            last,
            exit,
            displaced,
            ..
        } = sources;
        Ok(Facts {
            f: self.f,
            events: self.events,
            literal: self.literal,
            gaps,
            discards,
            closes,
            exit,
            displaced,
            parts,
            restored,
            paths,
            held,
            through_use,
            last,
            indirect,
            referents,
            shared: Shared {
                targets,
                references,
                loans,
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
