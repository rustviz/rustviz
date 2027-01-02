//! A mark with a restricted set of payers can also say that
//! something is still borrowed. Test the latter on the other
//! arrivals too, at the same operation on each arrival.
use super::*;
use crate::steps::words::BorrowedPlace;

use crate::steps::audit::contract::corresponding;

pub(super) fn where_present(
    arrivals: &[Visit<'_>],
    witness: (usize, Id),
    mut passing: Ways,
    place: BorrowedPlace,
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
        if w.shared.suspended.keys().any(|&k|
            (k,usize::MAX)<=date && matches!(w.events[k].action,
                Action::Borrow{source,access,..} if source.slot==owner && access.through==(place==BorrowedPlace::Referent))) {covered|=1<<i; continue }
        if w.shared.ends.iter().any(|end| {
            matches!(w.events[end.issue].action,
                Action::Borrow{source,access,..}
                    if source.slot==owner && access.through==(place==BorrowedPlace::Referent))
                && (end.issue, usize::MAX) <= date
                && crate::steps::audit::contract::completion(w, end) > date
        }) {
            covered |= 1 << i;
        }
    }
    Ok(covered)
}
