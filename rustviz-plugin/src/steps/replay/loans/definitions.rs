//! Per-walk definitions. The point before instruction i sees the
//! latest definition whose prefix length is at most i. A write
//! in i is still invisible to every operand of that instruction.
use super::*;

#[derive(Default)]
pub(super) struct Definitions(BTreeMap<Local, Vec<Carrier>>);

impl Definitions {
    pub(super) fn add(&mut self, local: Local, c: Carrier) -> Check<()> {
        let history = self.0.entry(local).or_default();
        if let Some(prior) = history.last() {
            if prior.first >= c.first
                || (prior.receipt.is_none() && c.receipt.is_some())
                || (prior.receipt.is_some() && c.receipt <= prior.receipt)
                || prior.region != c.region
            {
                return Err(bad(c.first, "out-of-order reference definition"));
            }
        }
        history.push(c);
        Ok(())
    }

    pub(super) fn at(&self, l: Local, step: usize) -> Option<&Carrier> {
        let history = self.0.get(&l)?;
        let end = history.partition_point(|c| c.first <= step);
        history[..end].last()
    }

    pub(super) fn first(&self, l: Local) -> Option<&Carrier> {
        self.0.get(&l)?.first()
    }

    pub(super) fn all(&self) -> impl Iterator<Item = (Local, &Carrier)> {
        self.0
            .iter()
            .flat_map(|(&l, history)| history.iter().map(move |c| (l, c)))
    }

    pub(super) fn next(&self, l: Local, step: usize) -> Option<usize> {
        let history = self.0.get(&l)?;
        let end = history.partition_point(|c| c.first <= step);
        history.get(end).map(|c| c.first)
    }

    // Liveness of the declaration can have holes, but on this
    // walk each new definition's demand must form a prefix up to
    // the *next* definition, even for self assignment.
    pub(super) fn check(
        &mut self,
        path: &[Location],
        outline: &Outline,
        live: &relations::Live,
    ) -> Check<()> {
        for (&local, history) in &mut self.0 {
            let first = history[0].first;
            if !outline
                .named(local)
                .is_some_and(|s| outline.vars[s].uninitialized)
                && path[..first].iter().any(|&loc| live.needed(local, loc))
            {
                return Err(bad(first, "demand before definition"));
            }
            let mut stop = path.len();
            for c in history.iter_mut().rev() {
                c.last = live.last(&path[..stop], local, c.first)?;
                stop = c.first;
            }
        }
        Ok(())
    }
}
