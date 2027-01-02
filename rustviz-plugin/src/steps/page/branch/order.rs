//! One order for simultaneous returns, including on visits with
//! different parents for the same reborrow. Projecting this order
//! leaves children before parents on every visit.
use super::*;

// A source token is the occurrence, even where local IDs differ.
fn token(h: &History, i: Id) -> usize {
    let Action::Borrow { source, .. } = h.events[i].action else {
        unreachable!()
    };
    source.token.start
}

// Each public reborrow has at most one parent. A format argument
// borrows the reference itself and also keeps every source of
// its contents, including multiple inputs of a single call.
fn parents(h: &History, issue: Id) -> impl Iterator<Item = Id> + '_ {
    h.shared.loans[&issue].parent.into_iter().chain(
        h.shared
            .arguments
            .get(&issue)
            .into_iter()
            .flat_map(|w| w.issues.iter().copied().skip(1)),
    )
}

fn ranks(paths: &Paths<History>) -> BTreeMap<usize, usize> {
    let mut children = BTreeMap::<Option<usize>, BTreeSet<usize>>::new();
    let mut depth = BTreeMap::<usize, usize>::new();
    for path in paths.iter() {
        let h = &path.value;
        for (n, &issue) in h.shared.loans.keys().enumerate() {
            let at = token(h, issue);
            let mut parents = parents(h, issue).peekable();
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

use super::after::At;

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct Class {
    pub date: At,
    group: usize,
    ordinal: usize,
}

pub(super) struct Sheet {
    pub ordered: Vec<Id>,
    pub classes: Vec<Class>,
}

// All the restrictions ending at one operation. Its child links
// skip intermediates whose own ends fall elsewhere.
#[derive(Default)]
struct Batch {
    sites: BTreeMap<usize, (Slot, Ways)>,
    children: BTreeMap<usize, BTreeSet<usize>>,
}

impl Batch {
    fn alternative(&self) -> bool {
        let mut first = BTreeMap::new();
        self.sites
            .values()
            .any(|&(s, ways)| *first.entry(s).or_insert(ways) != ways)
    }

    // Classifying by the owner alone can make a cycle. Two arms
    // can each introduce the same names for a reborrow chain in
    // opposite order. Count the dependent names including oneself.
    // Within a cycle count actual steps from the outermost use.
    fn layers(&self, rank: &BTreeMap<usize, usize>) -> BTreeMap<usize, (usize, usize)> {
        if !self.alternative() {
            return self.sites.keys().map(|&k| (k, (rank[&k], 0))).collect();
        }
        let mut below = BTreeMap::<Slot, Vec<Slot>>::new();
        for (k, children) in &self.children {
            let s = self.sites[k].0;
            below
                .entry(s)
                .or_default()
                .extend(children.iter().map(|j| self.sites[j].0));
        }
        let mut size = BTreeMap::new();
        for &(slot, _) in self.sites.values() {
            size.entry(slot).or_insert_with(|| {
                let mut seen = BTreeSet::new();
                let mut stack = vec![slot];
                while let Some(s) = stack.pop() {
                    if seen.insert(s) {
                        if let Some(next) = below.get(&s) {
                            stack.extend_from_slice(next);
                        }
                    }
                }
                seen.len()
            });
        }
        let mut by_issue = self.sites.iter().collect::<Vec<_>>();
        by_issue.sort_unstable_by_key(|&(k, _)| rank[k]);
        let mut layers = BTreeMap::new();
        for (&k, &(s, _)) in by_issue {
            let n = size[&s];
            let height = self
                .children
                .get(&k)
                .into_iter()
                .flatten()
                .filter_map(|j| {
                    let (m, h) = layers[j];
                    debug_assert!(m <= n);
                    (m == n).then_some(h + 1)
                })
                .max()
                .unwrap_or(0);
            layers.insert(k, (n, height));
        }
        layers
    }
}

// A direct payment can be attached to the original argument.
// Give it a different position even beside an end at the same call.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum From {
    Name(Slot),
    Call,
    Owner,
    Direct,
}

fn sender(e: &history::LoanEnd) -> From {
    use history::{End, Holder};
    match &e.point {
        End::Entry { departed, .. } => From::Name(departed[0].slot),
        End::Use(u) => match u.by {
            Holder::Named { slot, .. }
            | Holder::Lifetime {
                slot,
                argument: None,
                ..
            } => From::Name(slot),
            Holder::Argument { operand, .. } if e.issue == operand => From::Direct,
            Holder::Argument { .. }
            | Holder::Lifetime {
                argument: Some(_), ..
            } => From::Call,
            _ => From::Owner,
        },
    }
}

pub(super) fn sheets(paths: &Paths<History>) -> Vec<Sheet> {
    let rank = ranks(paths);
    let mut batches = BTreeMap::<At, Batch>::new();
    for (i, p) in paths.iter().enumerate() {
        let h = &p.value;
        let times: BTreeMap<_, _> = h
            .shared
            .ends
            .iter()
            .map(|e| (e.issue, At::end(h, e)))
            .collect();
        for (&issue, &time) in &times {
            let key = token(h, issue);
            let batch = batches.entry(time).or_default();
            batch
                .sites
                .entry(key)
                .or_insert((h.shared.loans[&issue].owner, 0))
                .1 |= 1 << i;
            // Keep the first simultaneous ancestor on *each*
            // path. A loan returned to the caller has no local date.
            for head in parents(h, issue) {
                if let Some(parent) = h.shared.lineage(head).find(|p| times.get(p) == Some(&time)) {
                    batch
                        .children
                        .entry(token(h, parent))
                        .or_default()
                        .insert(key);
                }
            }
        }
    }
    let layers: BTreeMap<_, _> = batches
        .into_iter()
        .map(|(t, b)| (t, b.layers(&rank)))
        .collect();
    let mut numbers = BTreeMap::new();
    paths
        .iter()
        .map(|p| {
            let h = &p.value;
            let positions: Vec<_> = h
                .shared
                .ends
                .iter()
                .map(|e| {
                    let date = At::end(h, e);
                    let issue = token(h, e.issue);
                    let Action::Borrow { source, access, .. } = h.events[e.issue].action else {
                        unreachable!()
                    };
                    let series = (date, layers[&date][&issue], source.slot, access, sender(e));
                    (e.at(&h.turns), series, rank[&issue])
                })
                .collect();
            let mut ordered: Vec<_> = (0..positions.len()).collect();
            ordered.sort_unstable_by_key(|&i| positions[i]);
            let mut count = BTreeMap::new();
            let mut classes = positions
                .iter()
                .map(|(_, series, _)| Class {
                    date: series.0,
                    group: 0,
                    ordinal: 0,
                })
                .collect::<Vec<_>>();
            for &id in &ordered {
                let next = numbers.len();
                let group = *numbers.entry(positions[id].1).or_insert(next);
                let n = count.entry(group).or_default();
                classes[id].group = group;
                classes[id].ordinal = *n;
                *n += 1;
            }
            Sheet { ordered, classes }
        })
        .collect()
}
