//! A loan can be issued on just one incoming path. A use after
//! convergence can still force that loan to be live on its own path.
//! Require an actual normal continuation as well as the borrow replay.
use super::*;

impl Compiler<'_, '_> {
    // The defining assignment need not be adjacent to the loan.
    // A conditional input can flow through temporaries into a single
    // aggregate, or into one of its binding's alternative initializers.
    // This path is necessary, not sufficient: the replay below must
    // still put exactly this loan in the holder at the invalidation.
    pub(super) fn carries(&self, from: Location, to: Location, defs: &[Location]) -> bool {
        let dom = self.mir.basic_blocks.dominators();
        let mut todo = vec![from];
        let mut seen = BTreeSet::new();
        while let Some(p) = todo.pop() {
            if !seen.insert(p) {
                continue;
            }
            if p == to {
                return true;
            }
            for &q in self.next.get(&p).into_iter().flatten() {
                if self.real_edge(p, q)
                    && !self.mir[q.block].is_cleanup
                    && !q.dominates(p, dom)
                    && (q == to || !defs.contains(&q))
                {
                    todo.push(q);
                }
            }
        }
        false
    }

    pub(super) fn alternate_holder(
        &self,
        local: Local,
        issue: Location,
        defs: &[Location],
        at: Location,
    ) -> Option<Location> {
        if self.mir.local_decls[local].mutability.is_mut() {
            return None;
        }
        let mut issued = defs
            .iter()
            .copied()
            .filter(|&d| self.carries(issue, d, defs) && self.carries(d, at, defs));
        let def = issued.next()?;
        issued.next().is_none().then_some(def)
    }
}
