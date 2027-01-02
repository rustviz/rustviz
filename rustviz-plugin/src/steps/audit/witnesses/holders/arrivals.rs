//! A compiler word keeps its prefix for provenance. Recover which
//! prefix led to this visit from the actual instruction sequence.
//! Only restrictions proved to cross that edge are still payable.
use super::*;
use crate::steps::history::Departed;

#[derive(Default)]
pub(in crate::steps::audit::witnesses) struct Arrivals {
    // Date zero of the next piece is the first instruction
    // following the loop's prelude, even on a direct match edge.
    header: Option<[usize; 2]>,
    closes: BTreeMap<Vec<[usize; 2]>, Vec<(Slot, Id, Site)>>,
    edges: BTreeMap<Vec<[usize; 2]>, (usize, BTreeSet<Id>)>,
    uses: BTreeMap<Slot, BTreeMap<usize, Site>>,
}

fn goes_back(h: &History) -> bool {
    h.piece.as_ref().is_some_and(|p| p.to.is_some())
}

impl Arrivals {
    pub(super) fn header(&mut self, proofs: &[&Proof]) -> Result<()> {
        for p in proofs {
            if !p.observed.piece.as_ref().is_some_and(|v| v.from.is_none()) {
                continue;
            }
            let before = &p.loans.instructions.path;
            for next in proofs {
                let path = &next.loans.instructions.path;
                if path.len() > before.len() && path.starts_with(before) {
                    let first = path[before.len()];
                    ensure!(
                        *self.header.get_or_insert(first) == first,
                        "inconsistent loop headers"
                    );
                }
            }
        }
        Ok(())
    }

    pub(super) fn successor(&self, proof: &Proof, index: usize) -> Option<[usize; 2]> {
        let path = &proof.loans.instructions.path;
        if index == path.len() && goes_back(&proof.observed) {
            self.header
        } else {
            path.get(index).copied()
        }
    }

    pub(super) fn collect(&mut self, proof: &Proof) -> Result<()> {
        let h = &proof.observed;
        let Some(p) = &h.piece else { return Ok(()) };
        let d = &proof.loans.instructions;
        ensure!(p.first <= h.events.len(), "bad visit prefix");
        if goes_back(h) && !d.path.is_empty() {
            let stops = h
                .closes
                .iter()
                .flat_map(|c| c.slots.iter().map(move |&s| (s, c.cut, c.block)))
                .collect();
            self.closes.insert(d.path.clone(), stops);
            let dues = h.shared.suspended.keys().copied().collect();
            let edge = (h.events.len(), dues);
            if let Some(other) = self.edges.insert(d.path.clone(), edge.clone()) {
                ensure!(edge == other, "inconsistent debts on one compiler path");
            }
        }
        if p.from.is_none() {
            return Ok(());
        }
        // A first read before any installation is visible from
        // the test. A path back with no installation adds no new
        // source sites beyond those of these same continuations.
        let mut written = BTreeSet::new();
        for e in &h.events[p.first..] {
            let source = match e.action {
                Enter { slot } | Empty { slot } => {
                    written.insert(slot);
                    continue;
                }
                Write { target, .. } => {
                    written.insert(target.slot);
                    continue;
                }
                Read { source, .. }
                | Load { source, .. }
                | Borrow { source, .. }
                | Store { target: source, .. }
                | DropThrough { target: source, .. }
                | Mention { source, .. } => source,
                _ => continue,
            };
            if d.named.contains_key(&source.slot) && !written.contains(&source.slot) {
                self.uses
                    .entry(source.slot)
                    .or_default()
                    .insert(source.token.start, source.token);
            }
        }
        Ok(())
    }

    pub(in crate::steps::audit::witnesses) fn prior_ends<'a>(
        &'a self,
        proof: &'a Proof,
    ) -> impl Iterator<Item = (Slot, Id, Site)> + 'a {
        let path = &proof.loans.instructions.path;
        self.closes
            .iter()
            .filter_map(move |(before, closed)| {
                (path.len() > before.len() && path.starts_with(before)).then_some(closed)
            })
            .flatten()
            .copied()
    }

    pub(super) fn next(&self, h: &History, slot: Slot) -> bool {
        goes_back(h) && self.uses.contains_key(&slot)
    }

    // Membership of the predecessor set is checked at that
    // predecessor. A strict prefix makes this induction finite.
    pub(super) fn owed(&self, proof: &Proof) -> Result<BTreeSet<Id>> {
        let h = &proof.observed;
        let mut due = BTreeSet::new();
        if h.first() > 0 && !proof.loans.instructions.path.is_empty() {
            let path = &proof.loans.instructions.path;
            let (_, (_, carried)) = self
                .edges
                .iter()
                .filter(|(edge, (n, _))| {
                    *n == h.first() && edge.len() < path.len() && path.starts_with(edge)
                })
                .max_by_key(|(edge, _)| edge.len())
                .context("missing earlier visit")?;
            due.extend(carried);
        }
        due.extend(h.shared.loans.range(h.first()..).map(|(&issue, _)| issue));
        Ok(due)
    }

    pub(super) fn check(&self, h: &History, issue: Id, held: &[Holding]) -> Result<()> {
        let mut debts = Vec::new();
        for v in held {
            if v.departure.is_some() || v.end != h.events.len() || !v.issues.contains(&issue) {
                continue;
            }
            let (slot, receipt) = match v.by {
                Holder::Named { slot, receipt } => (slot, Some(receipt)),
                Holder::Lifetime {
                    slot,
                    receipt,
                    argument: None,
                } => (slot, receipt),
                Holder::Parameter { slot } => {
                    debts.push(Departed {
                        slot,
                        receipt: None,
                        uses: Vec::new(),
                    });
                    continue;
                }
                _ => bail!("private operand across a loop test"),
            };
            let uses = self
                .uses
                .get(&slot)
                .context("loan without later uses")?
                .values()
                .copied()
                .collect();
            debts.push(Departed {
                slot,
                receipt,
                uses,
            });
        }
        debts.sort_by_key(|d| (d.slot, d.receipt));
        ensure!(
            goes_back(h) && !debts.is_empty() && h.shared.suspended.get(&issue) == Some(&debts),
            "wrong holders or uses on return to the test"
        );
        Ok(())
    }
}
