//! A transfer keeps its place even if both ends name calls with
//! identical spelling. Read the geometry back in delivery order.
use super::*;

impl Geometry {
    pub(super) fn calls(&mut self, c: &Contract) -> Result<()> {
        use Subject::*;
        let mut inputs = BTreeMap::<Id, Vec<Id>>::new();
        let mut previous = None;
        for (&id, t) in &c.transfers {
            if let Call(q) = t.to {
                let (_, x) = self.endpoints[&id];
                let y = self.order[&(id, usize::MAX, 0)];
                let fixed = matches!(t.from, Slot(_));
                // Columns are all to the left of free pairs. It
                // suffices to compare neighbouring arrivals. A run
                // of columns may permute only within that space.
                ensure!(
                    id < q
                        && previous.is_none_or(|(v, u, column)| {
                            v < y || (v == y && (column && fixed || u < x))
                        }),
                    "reversed call inputs"
                );
                previous = Some((y, x, fixed));
                inputs.entry(q).or_default().push(id);
            }
        }

        // Only the result of a call with a single incoming arrow
        // can depart from the very sign where that input arrived.
        // Decide this from all the obligations, across all rows.
        let mut edge = BTreeMap::new();
        for (&id, t) in &c.transfers {
            let (Call(_) | Build(..), Call(_) | Build(..)) = (t.from, t.to) else {
                continue;
            };
            let (a, b) = self.endpoints[&id];
            let (left, right) = if a < b {
                (a - cut(t.from), b + cut(t.to))
            } else {
                (b - cut(t.to), a + cut(t.from))
            };
            let shares = match (t.from, t.to, inputs.get(&id).map(Vec::as_slice)) {
                (Call(_), Call(_), Some(&[p])) => {
                    let prior = &c.transfers[&p];
                    matches!(prior.from, Call(_))
                        && prior.row == t.row
                        && p + 1 == id
                        && !self.barriers.contains(&id)
                }
                _ => false,
            };
            if shares {
                ensure!(
                    self.meetings.remove(&id) == Some(id),
                    "separated consecutive calls"
                );
            } else {
                let bound = edge
                    .get(&t.row)
                    .copied()
                    .or_else(|| self.columns.last_key_value().map(|(_, x)| x + 52));
                ensure!(
                    bound.is_none_or(|x| x < left),
                    "reversed or overlapping free pairs"
                );
            }
            edge.insert(t.row, right);
        }
        ensure!(self.meetings.is_empty(), "unexpected shared sign");
        Ok(())
    }
}
