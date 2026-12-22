//! Phase is a property of paths carrying a particular issuance. A
//! predecessor on which that loan was never issued contributes neither
//! a reservation nor an activation at a join.
use super::*;

#[derive(Clone, Copy, Eq, PartialEq)]
pub(in super::super) enum Phase {
    Reserved,
    Active,
    Mixed,
}

impl Phase {
    pub(super) fn reserved(self) -> bool {
        self == Self::Reserved
    }
}

impl<'tcx> Compiler<'_, 'tcx> {
    pub(super) fn phase_at(&self, k: usize, at: Location) -> Option<Phase> {
        let (&issue, loan) = self.bwf.borrow_set.location_map().get_index(k)?;
        let active = match loan.activation_location() {
            TwoPhaseActivation::NotTwoPhase => return Some(Phase::Active),
            TwoPhaseActivation::NotActivated => return None,
            TwoPhaseActivation::ActivatedAt(p) => p,
        };
        if at == issue {
            return Some(Phase::Reserved);
        }
        let region = self.raw.regions.get(&loan.region().as_u32())?;
        let mut cache = self.phases.borrow_mut();
        let phases = cache.entry(k).or_insert_with(|| {
            let mut result = BTreeMap::new();
            let mut todo = vec![(issue.successor_within_block(), false)];
            while let Some((p, mut started)) = todo.pop() {
                if p == issue || self.mir[p.block].is_cleanup || !region.contains(&loc(p)) {
                    continue;
                }
                started |= p == active;
                let phase = if started {
                    Phase::Active
                } else {
                    Phase::Reserved
                };
                match result.entry(p) {
                    std::collections::btree_map::Entry::Vacant(slot) => {
                        slot.insert(phase);
                    }
                    std::collections::btree_map::Entry::Occupied(mut slot) => {
                        if *slot.get() == phase || *slot.get() == Phase::Mixed {
                            continue;
                        }
                        slot.insert(Phase::Mixed);
                    }
                }
                if self.raw.killed.contains(&(k as u32, loc(p))) {
                    continue;
                }
                // Include borrowck's imaginary pattern edges. They
                // contribute to what the compiler rejects as well.
                todo.extend(
                    self.next
                        .get(&p)
                        .into_iter()
                        .flatten()
                        .map(|&q| (q, started)),
                );
            }
            result
        });
        phases.get(&at).copied()
    }
}

impl<'tcx> State<'_, 'tcx> {
    // Independent replay. Trace the sample back to a fresh issuance,
    // using rustc's point table and kill relation. Stop before crossing
    // another issue of the same loan on a previous iteration.
    pub(super) fn replay_active(c: &Compiler<'_, 'tcx>, k: usize, point: Location) -> Option<bool> {
        let (&issue, data) = c.bwf.borrow_set.location_map().get_index(k)?;
        let active = match data.activation_location() {
            TwoPhaseActivation::NotTwoPhase => return Some(true),
            TwoPhaseActivation::NotActivated => return None,
            TwoPhaseActivation::ActivatedAt(p) => p,
        };
        if point == issue {
            return Some(false);
        }
        let facts = c.bwf.input_facts.as_ref()?;
        let table = c.bwf.location_table.as_ref()?;
        let &(vid, index, origin) = facts
            .loan_issued_at
            .iter()
            .find(|(_, i, _)| i.index() == k)?;
        if table.to_location(origin) != issue || vid.as_u32() != data.region().as_u32() {
            return None;
        }
        let live = c.raw.regions.get(&vid.as_u32())?;
        let mut reserved = false;
        let mut seen = BTreeSet::new();
        let mut stack = vec![(point, false)];
        while let Some((p, past_activation)) = stack.pop() {
            if !seen.insert((p, past_activation))
                || !live.contains(&loc(p))
                || c.mir[p.block].is_cleanup
            {
                continue;
            }
            let started = past_activation || p == active;
            for &prev in c.prev.get(&p).into_iter().flatten() {
                if prev == issue {
                    if started {
                        return Some(true);
                    }
                    reserved = true;
                } else if !facts
                    .loan_killed_at
                    .contains(&(index, table.mid_index(prev)))
                {
                    stack.push((prev, started));
                }
            }
        }
        reserved.then_some(false)
    }
}
