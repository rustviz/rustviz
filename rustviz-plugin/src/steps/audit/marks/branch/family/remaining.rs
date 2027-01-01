//! A mark with a restricted set of payers can also say that
//! something is still borrowed. Test the latter on the other
//! arrivals too, at the same operation on each arrival.
use super::*;
use crate::steps::words::BorrowedPlace;

type Date = (Id, usize);

// Match an instruction by the role of its operand and its entire
// source extent. Local event numbers can differ after a join.
fn corresponding(v: &Facts<'_>, e: &history::LoanEnd, w: &Facts<'_>) -> Result<Date> {
    use Action::*;
    let Some(u) = e.last() else {
        let history::End::Entry { turn, .. } = e.point else {
            unreachable!()
        };
        let t = &v.turns[turn];
        let other = w
            .turns
            .iter()
            .find(|a| a.fork.extent == t.fork.extent && a.arm == t.arm)
            .context("no corresponding entrance")?;
        return Ok((other.start, other.fork.test.end));
    };
    let same = |a: &history::Action| match (&v.events[u.after].action, a) {
        (
            Compute {
                operator: history::Operator::CopyElement,
                site: left,
                ..
            },
            Compute {
                operator: history::Operator::CopyElement,
                site: right,
                ..
            },
        ) => left == right,
        (InspectResult { call: x }, InspectResult { call: y })
        | (Complete { call: x }, Complete { call: y }) => {
            matches!((&v.events[*x].action,&w.events[*y].action),(Call{path:a,..},Call{path:b,..}) if a==b)
        }
        (Read { source: x, .. }, Read { source: y, .. })
        | (Load { source: x, .. }, Load { source: y, .. })
        | (Write { target: x, .. }, Write { target: y, .. })
        | (Store { target: x, .. }, Store { target: y, .. })
        | (DropThrough { target: x, .. }, DropThrough { target: y, .. })
        | (Mention { source: x, .. }, Mention { source: y, .. }) => x == y,
        (Inspect { slot: x, .. }, Inspect { slot: y, .. })
        | (Retire { slot: x }, Retire { slot: y }) => x == y,
        _ => false,
    };
    let mut positions = w.events.iter().enumerate().filter(|(_, e)| same(&e.action));
    let (id, _) = positions.next().context("no corresponding use")?;
    ensure!(positions.next().is_none(), "several occurrences of one use");
    Ok((id, usize::MAX))
}

pub(super) fn throughout(
    arrivals: &[Visit<'_>],
    witness: (usize, Id),
    mut passing: Ways,
    place: BorrowedPlace,
) -> Result<bool> {
    let h = &arrivals[witness.0].history;
    let e = &h.shared.ends[witness.1];
    let owner = h.shared.loans[&e.issue].owner;
    while passing != 0 {
        let i = passing.trailing_zeros() as usize;
        passing &= passing - 1;
        let w = &arrivals[i].history;
        let date = corresponding(h, e, w)?;
        if !w.shared.ends.iter().any(|end| {
            matches!(w.events[end.issue].action,
                Action::Borrow{source,access,..}
                    if source.slot==owner && access.through==(place==BorrowedPlace::Referent))
                && (end.issue, usize::MAX) <= date
                && crate::steps::audit::contract::completion(w, end) > date
        }) {
            return Ok(false);
        }
    }
    Ok(true)
}
