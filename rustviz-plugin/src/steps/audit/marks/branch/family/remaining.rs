//! A mark with a restricted set of payers can also say that
//! something is still borrowed. Test the latter on the other
//! arrivals too, at the same operation on each arrival.
use super::*;
use crate::steps::words::{BorrowedPlace, Coverage, Remaining};

/// Index each claim by its subject. Record the order first seen
/// at each incidence so an arrow can omit an owner-only witness.
#[derive(Default)]
pub(super) struct Statements {
    occurrences: BTreeMap<BorrowedPlace, BTreeMap<usize, usize>>,
    others: BTreeMap<BorrowedPlace, Ways>,
}

impl Statements {
    pub fn read(&mut self, i: usize, rest: &Remaining) -> Result<()> {
        ensure!(!rest.0.is_empty(), "empty local restriction");
        for (j, (place, c)) in rest.0.iter().enumerate() {
            ensure!(
                *c == Coverage::LOCAL
                    && self
                        .occurrences
                        .entry(place.clone())
                        .or_default()
                        .insert(i, j)
                        .is_none(),
                "duplicate or uncertain local restriction"
            );
        }
        Ok(())
    }

    pub fn extend(
        &mut self,
        f: &Function,
        arrivals: &[Visit<'_>],
        witness: (usize, Id),
        passing: Ways,
    ) -> Result<()> {
        for place in self.occurrences.keys() {
            let covered = where_present(f, arrivals, witness, passing, place)?;
            self.others.insert(place.clone(), covered);
        }
        Ok(())
    }

    pub fn sentence(&self, arrivals: Ways, support: Ways) -> Option<Remaining> {
        let mut ordered = BTreeMap::new();
        for (place, visits) in &self.occurrences {
            if let Some(at) = visits.iter().find(|&(&i, _)| support & (1 << i) != 0) {
                let rest = self.others.get(place).copied().unwrap_or_default();
                let on = visits.keys().fold(rest, |ways, i| ways | (1 << i));
                ordered.insert(at, (place.clone(), Coverage { arrivals, on }));
            }
        }
        (!ordered.is_empty()).then(|| Remaining(ordered.into_values().collect()))
    }
}

use crate::steps::audit::contract::corresponding;

fn where_present(
    f: &Function,
    arrivals: &[Visit<'_>],
    witness: (usize, Id),
    mut passing: Ways,
    place: &BorrowedPlace,
) -> Result<Ways> {
    let mut covered = 0;
    let h = &arrivals[witness.0].history;
    let e = &h.shared.ends[witness.1];
    let owner = h.shared.loans[&e.issue].owner;
    while passing != 0 {
        let i = passing.trailing_zeros() as usize;
        passing &= passing - 1;
        let w = &arrivals[i].history;
        let date = corresponding(h, e, w)?;
        let mut found = BTreeSet::new();
        let mut plain = false;
        let mut through = false;
        for (&k, loan) in w.shared.loans.range(..=date.0) {
            if loan.owner != owner
                || (k, usize::MAX) > date
                || w.shared.ends.iter().any(|end| {
                    end.issue == k && crate::steps::audit::contract::completion(w, end) <= date
                })
            {
                continue;
            }
            let Action::Borrow { access, .. } = w.events[k].action else {
                bail!("missing owner of a loan")
            };
            if loan.field.is_none() {
                if access.through {
                    through = true
                } else {
                    plain = true
                }
            }
            found.insert(w.borrowed_label(f, k)?);
        }
        if match place {
            BorrowedPlace::Binding => plain,
            BorrowedPlace::Referent => through,
            BorrowedPlace::Named(name) => found.contains(name),
        } {
            covered |= 1 << i;
        }
    }
    Ok(covered)
}
