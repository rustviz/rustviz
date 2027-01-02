//! A shared sign continues a chain in the free space at the right.
//! Even a single column at one end could pull a later argument to
//! the left of an earlier one.
use super::*;
use std::collections::BTreeSet;

fn pair(m: &Moment) -> Option<(Id, Id)> {
    let arrow = m.arrow.as_ref()?;
    let (Port::Function(from), Port::Function(to)) = (arrow.from, arrow.to) else {
        return None;
    };
    debug_assert_eq!(arrow.word.fact, Fact::Event(from));
    Some((from, to))
}

// Indices of moments continuing the preceding pair. Count all
// arrow inputs across the body, including those on other rows.
pub(super) fn continuations(moments: &[Moment], h: &History) -> BTreeSet<usize> {
    let cuts: BTreeSet<_> = h
        .gaps
        .iter()
        .map(|g| g.cut)
        .chain(h.closes.iter().map(|c| c.cut))
        .chain(h.shared.ends.iter().map(|e| e.after + 1))
        .collect();
    let mut inputs = vec![0; h.events.len()];
    for m in moments {
        if let Some(Port::Function(q)) = m.arrow.as_ref().map(|a| a.to) {
            inputs[q] += 1;
        }
    }
    moments
        .windows(2)
        .enumerate()
        .filter_map(|(index, items)| {
            let (p, q) = pair(&items[0])?;
            let (s, _) = pair(&items[1])?;
            (q == s
                && inputs[q] == 1
                && p + 1 == q
                && items[0].row == items[1].row
                && !cuts.contains(&q))
            .then_some(index + 1)
        })
        .collect()
}
