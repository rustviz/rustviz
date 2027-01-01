//! Independent order for simultaneous ends. The address of an
//! issue in the union is the least path from any root. A complete
//! path sorts after every proper continuation of itself.
use super::*;

pub(super) fn occurrence(h: &Facts<'_>, k: Id) -> Result<usize> {
    let Action::Borrow { source, .. } = h.events[k].action else {
        bail!("no public issue")
    };
    Ok(source.token.start)
}

impl Facts<'_> {
    // Recover the dependency layer from the checked path of
    // suppliers. An old, already settled parent imposes no order.
    pub(in crate::steps::audit) fn layer(&self, end: usize) -> Option<usize> {
        if self.entry == 0 && self.to.is_none() {
            return None;
        }
        let e = &self.shared.ends[end];
        let issue = e.issue;
        let implicit = self.shared.arguments.get(&issue).and_then(|w| w.through);
        let chain = &self.paths[&implicit.unwrap_or(issue)];
        let point = e.at(&self.turns);
        Some(
            self.shared
                .ends
                .iter()
                .filter(|p| {
                    p.issue != issue && p.at(&self.turns) == point && chain.contains(&p.issue)
                })
                .count(),
        )
    }
}

impl Contract {
    pub(in crate::steps::audit) fn end_order(
        visits: &[Facts<'_>],
    ) -> Result<BTreeMap<usize, usize>> {
        if visits.iter().any(|h| h.entry != 0) {
            return Ok(BTreeMap::new());
        }
        let mut levels = BTreeMap::<usize, usize>::new();
        let mut earlier = BTreeMap::<usize, BTreeSet<usize>>::new();
        for h in visits {
            let mut chain = vec![];
            for (i, e) in h.events.iter().enumerate() {
                if !matches!(e.action, Action::Borrow { .. }) {
                    continue;
                }
                let at = occurrence(h, i)?;
                let loan = h.shared.loans.get(&i).context("borrow without loan")?;
                let held = h.shared.arguments.get(&i).and_then(|a| a.through);
                ensure!(
                    held.is_none() || loan.parent.is_none(),
                    "two parents for a release"
                );
                if let Some(k) = held.or(loan.parent) {
                    ensure!(k < i, "parent not yet issued");
                    earlier.entry(at).or_default().insert(occurrence(h, k)?);
                }
                let d = levels.entry(at).or_default();
                *d = (*d).max(chain.len());
                chain.push(at);
            }
            ensure!(chain.len() == h.shared.loans.len(), "incomplete issue list");
        }
        let mut order = levels.iter().map(|(&k, &n)| (n, k)).collect::<Vec<_>>();
        order.sort_unstable();
        let mut paths = BTreeMap::<usize, Vec<usize>>::new();
        for (rank, (_, k)) in order.into_iter().enumerate() {
            let mut path = Vec::new();
            for predecessor in earlier.remove(&k).unwrap_or_default() {
                let candidate = paths.get(&predecessor).context("unordered loan families")?;
                if path.is_empty() || candidate < &path {
                    path.clone_from(candidate);
                }
            }
            // Both the earlier comparison and the final sort put
            // the sentinel above every later issue.
            path.pop();
            path.extend([rank, usize::MAX]);
            paths.insert(k, path);
        }
        let mut ranked = paths.into_iter().map(|(s, p)| (p, s)).collect::<Vec<_>>();
        ranked.sort_unstable();
        Ok(ranked
            .into_iter()
            .enumerate()
            .map(|(i, (_, s))| (s, i))
            .collect())
    }
}
