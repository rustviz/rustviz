//! A span on an instruction can cover a whole assignment. It
//! does not identify the pointer used on a different arm. Record
//! the demand by MIR location first. Resolve it only after the
//! actual walk through that instruction has identified the token.
use super::*;
use crate::steps::{arithmetic::Step, Site};

type Sites = BTreeMap<usize, Site>;

#[derive(Debug, PartialEq, Eq, Default)]
pub(super) struct Index {
    tokens: BTreeMap<(Location, Slot), Sites>,
    pending: BTreeMap<(usize, Slot), BTreeSet<Location>>,
    next: BTreeMap<Slot, BTreeSet<Location>>,
}

impl Index {
    pub(super) fn note_exit(&mut self, slot: Slot, uses: BTreeSet<Location>) -> Check<()> {
        if self.next.get(&slot).is_some_and(|old| *old != uses) {
            return Err(bad(0, "inconsistent suspension"));
        }
        self.next.insert(slot, uses);
        Ok(())
    }
    pub(super) fn note(&mut self, turn: usize, slot: Slot, uses: BTreeSet<Location>) -> Check<()> {
        let wanted = self
            .pending
            .entry((turn, slot))
            .or_insert_with(|| uses.clone());
        if wanted != &uses {
            return Err(bad(turn, "different uses of one departing holder"));
        }
        Ok(())
    }

    pub(super) fn index(
        &mut self,
        m: &Machine<'_, '_>,
        h: &History,
        live: &relations::Live,
    ) -> Check<()> {
        if m.visits.is_empty() && h.piece.is_none() {
            return Ok(());
        }
        // An update can read its destination several times in the
        // checked arithmetic sequence. Only those instructions of
        // the group with an actual use count for that pointer.
        let mut groups = BTreeMap::new();
        let mut start = 0;
        for (i, p) in m.path.iter().enumerate() {
            match m.program.arithmetic.steps.get(p) {
                Some(Step::Diagnostic) => continue,
                Some(Step::Compute { .. }) => {
                    for k in start..=i {
                        groups.insert(k, start..=i);
                    }
                }
                None => {}
            }
            start = i + 1;
        }
        for (e, &step) in h.events.iter().zip(&m.points) {
            let (Read { source, .. }
            | Load { source, .. }
            | Store { target: source, .. }
            | DropThrough { target: source, .. }
            | Borrow { source, .. }
            | Mention { source, .. }) = e.action
            else {
                continue;
            };
            let slot = source.slot;
            let v = &m.outline.vars[slot];
            if !v.kind.is_reference() {
                continue;
            }
            let at = step
                .checked_sub(1)
                .ok_or(bad(step, "pointer use before entry"))?;
            for k in groups.get(&at).cloned().unwrap_or(at..=at) {
                let p = m.path[k];
                if live.uses(v.local, p) {
                    self.tokens
                        .entry((p, slot))
                        .or_default()
                        .insert(source.token.start, source.token);
                }
            }
        }
        Ok(())
    }
}

pub(super) fn complete(paths: &mut crate::steps::Paths<super::super::Proof>) -> Check<()> {
    let mut tokens = BTreeMap::new();
    for path in paths.iter() {
        for (&key, sites) in &path.value.loans.departures.tokens {
            if tokens
                .insert(key, sites.clone())
                .is_some_and(|prev| prev != *sites)
            {
                return Err(bad(0, "different tokens for one pointer use"));
            }
        }
    }
    for proof in paths.values_mut() {
        for d in proof.observed.shared.suspended.values_mut().flatten() {
            let Some(future) = proof.loans.departures.next.get(&d.slot) else {
                if d.receipt.is_none() {
                    continue;
                }
                return Err(bad(0, "missing later use"));
            };
            let mut uses = Sites::new();
            for p in future {
                let links = tokens
                    .get(&(*p, d.slot))
                    .ok_or(bad(0, "no token for later use"))?;
                uses.extend(links.iter().map(|(&k, &v)| (k, v)));
            }
            d.uses = uses.into_values().collect();
        }
        let pending = &proof.loans.departures.pending;
        for end in &mut proof.observed.shared.ends {
            let End::Entry { turn, departed } = &mut end.point else {
                continue;
            };
            for d in departed {
                let mut uses = Sites::new();
                for p in pending.get(&(*turn, d.slot)).ok_or(Error::Choices)? {
                    let links = tokens
                        .get(&(*p, d.slot))
                        .ok_or(bad(*turn, "no token for a departing use"))?;
                    uses.extend(links.iter().map(|(&k, &v)| (k, v)));
                }
                d.uses = uses.into_values().collect();
            }
        }
    }
    Ok(())
}
