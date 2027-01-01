//! The end of a pointer value can cut short demand that reaches
//! further. Follow each through-loan back to the installation it
//! actually borrows. Keep the later demand as a separate witness.
use super::*;

#[derive(Clone, Copy)]
pub(super) enum Limit {
    Storage(Id),
    Replacement(Id),
}

impl Limit {
    pub(super) fn at(self) -> Id {
        match self {
            Self::Storage(k) | Self::Replacement(k) => k,
        }
    }

    pub(super) fn clip(self, h: &History, slot: Slot, demand: &Holding) -> Option<Holder> {
        let point = demand.until(h);
        let last = match demand.departure {
            Some(turn) => history::Requirement::Entrance { turn },
            None => history::Requirement::Use(point.0),
        };
        match self {
            Self::Storage(k) if (k, usize::MAX) < point => Some(Holder::Storage { slot, last }),
            Self::Replacement(k) if (k, usize::MAX) <= point => {
                Some(Holder::Replaced { slot, last })
            }
            _ => None,
        }
    }
}

pub(super) fn limits(
    f: &Function,
    proof: &Proof,
    retired: &BTreeMap<Slot, Id>,
    required: &Obligations,
    held: &mut Vec<Holding>,
) -> Result<BTreeMap<Id, Limit>> {
    let h = &proof.observed;
    let mut boundaries = BTreeMap::new();
    // A mutable parameter has no StorageDead. Its lifetime can
    // receive a loan even on an alternative normal path. Establish
    // the demand up to Return before considering the base's limit.
    for slot in 0..f.parameters {
        let v = &f.bindings[slot];
        if v.mutable && v.ty.is_mutable_reference() {
            let date = proof.loans.instructions.path.len();
            let end = event(
                proof,
                date,
                |a| matches!(*a, Retire { slot: s } if s == slot),
            )?;
            ensure!(
                h.events[end].row == v.scope.last && !retired.contains_key(&slot),
                "wrong parameter retirement"
            );
            boundaries.insert(slot, end);
            for issue in required.for_slot(slot) {
                held.push(Holding {
                    start: issue,
                    end,
                    departure: None,
                    by: Holder::Parameter { slot },
                    issues: vec![issue],
                });
            }
        }
    }
    let count = h
        .events
        .iter()
        .filter(|e| matches!(e.action, Retire { .. }))
        .count();
    ensure!(
        count == retired.len() + boundaries.len(),
        "extra retirement"
    );

    let mut limits = BTreeMap::new();
    let mut next = retired
        .iter()
        .map(|(&s, &k)| (s, Limit::Storage(k)))
        .collect::<BTreeMap<_, _>>();
    for (id, e) in h.events.iter().enumerate().rev() {
        match e.action {
            Write { target, .. } if h.shared.references.contains_key(&id) => {
                next.insert(target.slot, Limit::Replacement(id));
            }
            Borrow { source, access, .. } if access.through => {
                if let Some(&end) = next.get(&source.slot) {
                    ensure!(id < end.at(), "borrow after pointer retirement");
                    limits.insert(id, end);
                }
            }
            _ => {}
        }
    }
    Ok(limits)
}
