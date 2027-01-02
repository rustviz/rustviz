//! One declaration table per function. Within it a receipt, a cut,
//! a pending operand or a loan witness belongs to one word of written
//! choices. A complete tree of words starts at each entry.
use super::Site;
use serde::{Serialize, Serializer};

/// The source counts ordinary words before expanding them. The compiler
/// independently bounds its unfolding, even for an excluded function.
pub(super) const MAX_WAYS: usize = 64;

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
pub(super) struct Choice {
    pub test: Site,
    /// From zero in written order, including an implicit skip.
    pub arm: usize,
    pub arity: usize,
}

#[derive(Debug, Serialize)]
pub(super) struct Path<T> {
    pub via: Vec<Choice>,
    pub value: T,
}

#[derive(Debug)]
pub(super) struct Paths<T> {
    words: Vec<Path<T>>,
    // One row per entry, one destination per leaf in tree order.
    // None returns. Only the first entry installs the parameters.
    exits: Vec<Vec<Option<usize>>>,
}

impl<T> TryFrom<Vec<Path<T>>> for Paths<T> {
    type Error = ();
    fn try_from(paths: Vec<Path<T>>) -> Result<Self, ()> {
        Self::from_entries(vec![vec![None; paths.len()]], paths)
    }
}

impl<T> Paths<T> {
    pub fn straight(value: T) -> Self {
        Self::try_from(vec![Path { via: vec![], value }]).unwrap()
    }

    // Discover entries by scanning the words of each complete tree
    // from left to right. A cycle cannot prove its own reachability.
    pub fn from_entries(exits: Vec<Vec<Option<usize>>>, words: Vec<Path<T>>) -> Result<Self, ()> {
        let mut rest = words.as_slice();
        let mut reached = 1;
        for (entry, row) in exits.iter().enumerate() {
            let (tree, tail) = rest.split_at_checked(row.len()).ok_or(())?;
            if entry >= reached || !Self::complete(tree) {
                return Err(());
            }
            for &to in row.iter().flatten() {
                if to == 0 || to > reached {
                    return Err(());
                }
                reached += usize::from(to == reached);
            }
            rest = tail;
        }
        if !rest.is_empty() || reached != exits.len() {
            return Err(());
        }
        Ok(Self { words, exits })
    }

    /// Is this the complete left-to-right list of leaves of a choice
    /// tree? Check each nonempty prefix group, including the root.
    /// No set insertion can erase a duplicate path or an empty arm.
    fn complete(tree: &[Path<T>]) -> bool {
        let mut groups = vec![(tree, 0)];
        while let Some((mut group, depth)) = groups.pop() {
            let Some(first) = group.first() else {
                return false;
            };
            let Some(&head) = first.via.get(depth) else {
                if group.len() != 1 {
                    return false;
                }
                continue;
            };
            if head.arity < 2 || head.arity > group.len() {
                return false;
            }
            for arm in 0..head.arity {
                let edge = Choice { arm, ..head };
                let n = group
                    .iter()
                    .take_while(|p| p.via.get(depth) == Some(&edge))
                    .count();
                if n == 0 {
                    return false;
                }
                groups.push((&group[..n], depth + 1));
                group = &group[n..];
            }
            if !group.is_empty() {
                return false;
            }
        }
        true
    }

    /// Leaf ranges and continuations in order of first discovery.
    pub fn entries(&self) -> impl ExactSizeIterator<Item = (&[Path<T>], &[Option<usize>])> {
        let mut rest = self.words.as_slice();
        self.exits.iter().map(move |row| {
            let (tree, tail) = rest.split_at(row.len());
            rest = tail;
            (tree, row.as_slice())
        })
    }

    pub fn len(&self) -> usize {
        self.words.len()
    }

    pub fn iter(&self) -> impl ExactSizeIterator<Item = &Path<T>> {
        self.words.iter()
    }

    /// Updating an answer must never change the choice tree.
    pub fn values_mut(&mut self) -> impl Iterator<Item = &mut T> {
        self.words.iter_mut().map(|p| &mut p.value)
    }

    /// Produce a separate result for each path, preserving its key.
    pub fn try_map<U, E>(
        &self,
        mut f: impl FnMut(&Path<T>) -> Result<U, E>,
    ) -> Result<Paths<U>, E> {
        self.words
            .iter()
            .map(|p| {
                Ok(Path {
                    via: p.via.clone(),
                    value: f(p)?,
                })
            })
            .collect::<Result<_, E>>()
            .map(|words| Paths {
                words,
                exits: self.exits.clone(),
            })
    }

    /// Match the whole ordered key lists before zipping any values.
    pub fn pair<'a, U>(
        &'a self,
        other: &'a Paths<U>,
    ) -> Option<impl Iterator<Item = (&'a T, &'a U)>> {
        if self.exits != other.exits
            || !self
                .words
                .iter()
                .map(|p| &p.via)
                .eq(other.words.iter().map(|p| &p.via))
        {
            return None;
        }
        Some(
            self.words
                .iter()
                .zip(&other.words)
                .map(|(a, b)| (&a.value, &b.value)),
        )
    }

    /// A reader for the straight language must never pick a favourite
    /// arm, even in the presence of an incomplete family.
    pub fn single(&self) -> Option<&T> {
        match &self.words[..] {
            [p] if p.via.is_empty() => Some(&p.value),
            _ => None,
        }
    }

    #[cfg(test)]
    pub fn single_mut(&mut self) -> &mut T {
        let [p] = self.words.as_mut_slice() else {
            panic!("expected a single path")
        };
        assert!(p.via.is_empty());
        &mut p.value
    }
}

// Preserve exactly the original lesson traces in the singleton case.
impl<T: Serialize> Serialize for Paths<T> {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        match self.single() {
            Some(value) => value.serialize(s),
            None if self.exits.len() == 1 => self.words.serialize(s),
            None => {
                use serde::ser::SerializeStruct;
                let mut graph = s.serialize_struct("Visits", 2)?;
                graph.serialize_field("exits", &self.exits)?;
                graph.serialize_field("words", &self.words)?;
                graph.end()
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn edge(start: usize, arm: usize) -> Choice {
        Choice {
            test: Site {
                first: 2,
                last: 2,
                start,
                end: start + 1,
            },
            arm,
            arity: 2,
        }
    }

    fn family() -> Paths<usize> {
        Paths::try_from(vec![
            Path {
                via: vec![edge(8, 0), edge(17, 0)],
                value: 5,
            },
            Path {
                via: vec![edge(8, 0), edge(17, 1)],
                value: 5,
            },
            Path {
                via: vec![edge(8, 1)],
                value: 6,
            },
        ])
        .unwrap()
    }

    #[test]
    fn equal_contents_still_owe_two_distinct_ways() {
        let a = family();
        let b = a.try_map(|p| Ok::<_, ()>(p.value + 1)).unwrap();
        assert!(a.single().is_none());
        assert_eq!(
            a.pair(&b).unwrap().collect::<Vec<_>>(),
            [(&5, &6), (&5, &6), (&6, &7)]
        );
        let mut other = family();
        for p in &mut other.words[..2] {
            p.via[1].test = edge(18, 0).test;
        }
        assert!(Paths::complete(&other.words));
        assert!(a.pair(&other).is_none());
        assert!(a.pair(&Paths::straight(5)).is_none());
        assert!(Paths::straight(5).pair(&a).is_none());
    }

    #[test]
    fn each_entry_owes_a_tree_and_each_leaf_a_destination() {
        let stem = || Path {
            via: vec![],
            value: 7,
        };
        let build = |exits| {
            let mut words = vec![stem()];
            words.extend(family().words);
            Paths::from_entries(exits, words)
        };
        let graph = build(vec![vec![Some(1)], vec![Some(1), None, Some(1)]]).unwrap();
        let changed = build(vec![vec![Some(1)], vec![None, Some(1), Some(1)]]).unwrap();
        assert!(graph.pair(&changed).is_none());
        let copy = graph.try_map(|p| Ok::<_, ()>(p.value.to_string())).unwrap();
        assert_eq!(copy.pair(&graph).unwrap().count(), 4);
        assert!(build(vec![vec![None], vec![Some(1), None, None]]).is_err());
        assert!(build(vec![vec![Some(1)], vec![None, None, Some(2)]]).is_err());
        assert!(build(vec![vec![Some(1)], vec![None, None, Some(0)]]).is_err());
        assert!(build(vec![vec![Some(1)], vec![None, None]]).is_err());
        assert!(build(vec![vec![Some(1)], vec![None; 4]]).is_err());
        assert!(build(vec![vec![Some(1), None], vec![None; 2]]).is_err());
        let forever =
            Paths::from_entries(vec![vec![Some(1)], vec![Some(1)]], vec![stem(), stem()]).unwrap();
        assert!(forever.single().is_none());
        assert!(forever.pair(&Paths::straight(7)).is_none());
    }

    #[test]
    fn the_keys_alone_must_form_a_whole_tree() {
        let edits: &[fn(&mut Vec<Path<usize>>)] = &[
            |v| v.clear(),
            |v| {
                v.pop();
            },
            |v| {
                v.remove(0);
            },
            |v| v.swap(0, 1),
            |v| v[1].via[1].arm = 0,
            |v| v[1].via[1].arity = 3,
            |v| v[1].via.truncate(1),
            |v| v[2].via.push(edge(40, 0)),
        ];
        for change in edits {
            let mut a = family();
            change(&mut a.words);
            assert!(Paths::try_from(a.words).is_err());
        }
    }
}
