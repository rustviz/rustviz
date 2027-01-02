//! One order for simultaneous returns, including on visits with
//! different parents for the same reborrow. Projecting this order
//! leaves children before parents on every visit.
use super::*;
use anyhow::{Context, Result};

// The site of a new issue is unique on this row. Two suppliers
// brought in from a prefix can have the same written occurrence.
// Their strict order is given by their identities in that prefix.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Issue {
    Earlier(usize, Id),
    Here((usize, usize)),
}

#[derive(Clone, Copy)]
struct Row<'h> {
    h: &'h History,
    first: Id,
    index: usize,
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Owner {
    Slot(Slot),
    Temporary((usize, usize)),
}

impl Row<'_> {
    fn key(&self, i: Id) -> Issue {
        if i < self.first {
            return Issue::Earlier(self.index, i);
        }
        let (source, _) = self.h.issue(i).expect("loan operation");
        Issue::Here(source.token.bounds())
    }

    fn owner(&self, k: Id) -> Owner {
        match self.h.events[k].action {
            Action::Lend { site, .. } => Owner::Temporary(site.bounds()),
            _ => Owner::Slot(self.h.shared.loans[&k].owner),
        }
    }

    fn pays(&self, e: &history::LoanEnd) -> bool {
        e.at(&self.h.turns).0 >= self.first
    }
}

// Include every input of a returned address. Formatting a
// reference also needs the loans carried by its contents.
fn parents(h: &History, issue: Id) -> impl Iterator<Item = Id> + '_ {
    h.shared.loans[&issue].parents.iter().copied().chain(
        h.shared
            .arguments
            .get(&issue)
            .into_iter()
            .flat_map(|w| w.issues.iter().copied().skip(1)),
    )
}

fn ranks(rows: &[Row<'_>]) -> BTreeMap<Issue, usize> {
    let mut children = BTreeMap::<Option<Issue>, BTreeSet<Issue>>::new();
    let mut depth = BTreeMap::<Issue, usize>::new();
    for row in rows {
        let h = row.h;
        for (n, &issue) in h.shared.loans.keys().enumerate() {
            let at = row.key(issue);
            let mut parents = parents(h, issue).peekable();
            if parents.peek().is_none() {
                children.entry(None).or_default().insert(at);
            }
            for k in parents {
                children.entry(Some(row.key(k))).or_default().insert(at);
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

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct Class<D> {
    pub date: D,
    group: usize,
    ordinal: usize,
}

pub(super) struct Sheet<D> {
    pub ordered: Vec<Id>,
    classes: BTreeMap<Id, Class<D>>,
}

// All the restrictions ending at one operation. Its child links
// skip intermediates whose own ends fall elsewhere.
#[derive(Default)]
struct Batch {
    sites: BTreeMap<Issue, (Owner, Ways)>,
    children: BTreeMap<Issue, BTreeSet<Issue>>,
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
    fn layers(&self, rank: &BTreeMap<Issue, usize>) -> BTreeMap<Issue, (usize, usize)> {
        if !self.alternative() {
            return self.sites.keys().map(|&k| (k, (rank[&k], 0))).collect();
        }
        let mut below = BTreeMap::<Owner, Vec<Owner>>::new();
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

// A direct end can be attached to its argument. Keep its input
// position even when another argument borrows the same place on
// only some visits. Its rank among borrows of that place can vary.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum From {
    Name(Slot),
    Call,
    Owner,
    Direct(usize),
}

fn sender(h: &History, e: &history::LoanEnd) -> Result<From> {
    use history::{End, Holder, Input};
    Ok(match &e.point {
        End::Entry { departed, .. } => From::Name(departed[0].slot),
        End::Use(u) => match u.by {
            Holder::Named { slot, .. }
            | Holder::Lifetime {
                slot,
                argument: None,
                ..
            } => From::Name(slot),
            Holder::Argument { operand, call } if e.issue == operand => {
                let Action::Call { ref args, .. } = h.events[call].action else {
                    anyhow::bail!("missing call at argument end")
                };
                let pos = args
                    .iter()
                    .position(|a| *a.address(&h.events) == Input::From(operand))
                    .context("missing argument position at direct end")?;
                From::Direct(pos)
            }
            Holder::Argument { .. }
            | Holder::Lifetime {
                argument: Some(_), ..
            } => From::Call,
            _ => From::Owner,
        },
    })
}

impl<D: Copy> Sheet<D> {
    pub(super) fn class(&self, id: Id) -> Class<D> {
        self.classes[&id]
    }
}

// Include all rows of all entries. A call supplies one date
// for each paid end. A parent can have ended in a prefix,
// but the ordering of its descendants still needs its site.
pub(super) fn sheets_for<'h, D: Copy + Ord>(
    entries: impl IntoIterator<Item = (&'h History, Id)>,
    date: impl Fn(usize, &History, &history::LoanEnd) -> D,
) -> Result<Vec<Sheet<D>>> {
    let rows = entries
        .into_iter()
        .enumerate()
        .map(|(index, (h, first))| Row { h, first, index })
        .collect::<Vec<_>>();
    let rank = ranks(&rows);
    let mut dates = Vec::with_capacity(rows.len());
    let mut batches = BTreeMap::<D, Batch>::new();
    for (i, row) in rows.iter().enumerate() {
        let h = row.h;
        let times: BTreeMap<_, _> = h
            .shared
            .ends
            .iter()
            .map(|e| (e.issue, row.pays(e).then(|| date(i, h, e))))
            .collect();
        for (&issue, &paid) in &times {
            let Some(time) = paid else { continue };
            let key = row.key(issue);
            let batch = batches.entry(time).or_default();
            batch.sites.entry(key).or_insert((row.owner(issue), 0)).1 |= 1 << i;
            // Keep every simultaneous ancestor, including those
            // reached through intermediates paid at another date.
            for head in parents(h, issue) {
                for parent in h
                    .shared
                    .lineage(head)
                    .filter(|p| times.get(p) == Some(&Some(time)))
                {
                    batch
                        .children
                        .entry(row.key(parent))
                        .or_default()
                        .insert(key);
                }
            }
        }
        dates.push(times);
    }
    let layers: BTreeMap<_, _> = batches
        .into_iter()
        .map(|(t, b)| (t, b.layers(&rank)))
        .collect();
    let mut numbers = BTreeMap::new();
    rows.iter()
        .zip(dates)
        .map(|(row, times)| {
            let h = row.h;
            let mut positions = vec![];
            for (id, e) in h.shared.ends.iter().enumerate() {
                let Some(date) = times[&e.issue] else {
                    continue;
                };
                let issue = row.key(e.issue);
                let (_, access) = h.issue(e.issue).expect("loan operation");
                let series = (
                    date,
                    layers[&date][&issue],
                    row.owner(e.issue),
                    access,
                    sender(h, e)?,
                );
                positions.push((e.at(&h.turns), series, rank[&issue], id));
            }
            positions.sort_unstable();
            let mut count = BTreeMap::new();
            let mut classes = BTreeMap::new();
            let mut ordered = vec![];
            for (_, series, _, id) in positions {
                let next = numbers.len();
                let group = *numbers.entry(series).or_insert(next);
                let n = count.entry(group).or_default();
                classes.insert(
                    id,
                    Class {
                        date: series.0,
                        group,
                        ordinal: *n,
                    },
                );
                *n += 1;
                ordered.push(id);
            }
            Ok(Sheet { ordered, classes })
        })
        .collect()
}
