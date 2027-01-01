//! One order for simultaneous returns, including on visits with
//! different parents for the same reborrow. Projecting this order
//! leaves children before parents on every visit.
use super::*;

// A source token is the occurrence, even where local IDs differ.
pub(super) fn token(h: &History, i: Id) -> usize {
    let Action::Borrow { source, .. } = h.events[i].action else {
        unreachable!()
    };
    source.token.start
}

pub(super) fn ranks(paths: &Paths<History>) -> BTreeMap<usize, usize> {
    let mut children = BTreeMap::<Option<usize>, BTreeSet<usize>>::new();
    let mut depth = BTreeMap::<usize, usize>::new();
    for path in paths.iter() {
        let h = &path.value;
        for (n, (&issue, loan)) in h.shared.loans.iter().enumerate() {
            let at = token(h, issue);
            // A formatter may read a result kept by several inputs.
            // Put that one leaf in every required family. The first
            // traversal to reach it fixes the display order.
            let mut parents = loan
                .parent
                .into_iter()
                .chain(
                    h.shared
                        .arguments
                        .get(&issue)
                        .into_iter()
                        .flat_map(|w| w.issues.iter().copied().skip(1)),
                )
                .peekable();
            if parents.peek().is_none() {
                children.entry(None).or_default().insert(at);
            }
            for k in parents {
                children.entry(Some(token(h, k))).or_default().insert(at);
            }
            let d = depth.entry(at).or_default();
            *d = (*d).max(n);
        }
    }
    // Postorder of the union. The first visit to a descendant
    // determines its position. Use an explicit stack even for a
    // long chain of reborrows. Siblings keep their issue order.
    let mut ranks = BTreeMap::new();
    let mut stack = vec![(None, false)];
    while let Some((node, leave)) = stack.pop() {
        if leave {
            if let Some(site) = node {
                ranks.insert(site, ranks.len());
            }
        } else if !node.is_some_and(|site| ranks.contains_key(&site)) {
            stack.push((node, true));
            if let Some(sites) = children.remove(&node) {
                let mut group = sites.into_iter().collect::<Vec<_>>();
                group.sort_by_key(|&s| (depth[&s], s));
                stack.extend(group.into_iter().rev().map(|s| (Some(s), false)));
            }
        }
    }
    debug_assert_eq!(ranks.len(), depth.len());
    ranks
}
