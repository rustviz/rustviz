//! A compiler location can occur at several distinct steps. Reuse
//! rustc's static bit, but keep track of each generating occurrence.
use super::*;

impl Machine<'_, '_> {
    pub(in crate::steps::replay) fn beginning(&self) -> usize {
        let Some(p) = self.program.iteration.as_ref() else {
            return 0;
        };
        self.path
            .iter()
            .rposition(|loc| loc.block == p.header() && loc.statement_index == 0)
            .unwrap_or(0)
    }
}

impl Walk<'_, '_> {
    pub(super) fn death(&self, l: Local, at: usize) -> Option<usize> {
        self.path.iter().enumerate().skip(at).find_map(|(i, p)| {
            let stmt = self.facts.body[p.block].statements.get(p.statement_index)?;
            matches!(stmt.kind,S::StorageDead(x) if x==l).then_some(i + 1)
        })
    }

    pub(super) fn occurrence(&self, index: usize, step: usize) -> Option<Id> {
        self.events(step).find(|e| {
            self.evidence
                .issues
                .get(e)
                .is_some_and(|w| w.index == index)
        })
    }

    // The last instruction is a real predecessor of the test.
    // A live variable here must reach at least one actual use through
    // its successor, unless it is kept by a universal obligation.
    pub(super) fn suspend(&mut self, h: &mut History, issue: Id, i: usize) -> Check<()> {
        let index = self.evidence.issues[&issue].index;
        let p = self.path[i];
        let mut debts = vec![];
        for (&l, indices) in &self.origins {
            if !indices.contains(&index) || !self.live.needed(l, p) {
                continue;
            }
            let slot = self
                .outline
                .named(l)
                .ok_or(bad(i, "anonymous operand at test"))?;
            let receipt = self.carriers.at(l, i).and_then(|v| v.receipt);
            let uses = self.live.after(l, p);
            if uses.is_empty() {
                return Err(bad(i, "no later use"));
            }
            self.evidence.departures.note_exit(slot, uses)?;
            debts.push(Departed {
                slot,
                receipt,
                uses: vec![],
            });
        }
        if let Some(&slot) = self.universal.get(&index) {
            debts.push(Departed {
                slot,
                receipt: None,
                uses: vec![],
            });
        }
        debts.sort_by_key(|d| (d.slot, d.receipt));
        if debts.is_empty() || h.shared.suspended.insert(issue, debts).is_some() {
            return Err(bad(i, "missing or repeated suspension"));
        }
        Ok(())
    }
}
