//! One declaration table per function. Within it a receipt, a cut,
//! a pending operand or a loan witness belongs to one complete path.
//! The path is a word of written choices, in evaluation order.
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
    /// A consequence of an earlier switch has one child on this prefix.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub determined: bool,
}

#[derive(Debug, Serialize)]
pub(super) struct Path<T> {
    pub via: Vec<Choice>,
    pub value: T,
}

#[derive(Debug)]
pub(super) struct Paths<T>(Vec<Path<T>>);

impl<T> TryFrom<Vec<Path<T>>> for Paths<T> {
    type Error = ();
    fn try_from(paths: Vec<Path<T>>) -> Result<Self, ()> {
        let result = Self(paths);
        result.complete().then_some(result).ok_or(())
    }
}

impl<T> Paths<T> {
    pub fn straight(value: T) -> Self {
        Self(vec![Path { via: vec![], value }])
    }

    /// Is this the complete left-to-right list of leaves of a choice
    /// tree? Check each nonempty prefix group, including the root.
    /// No set insertion can erase a duplicate path or an empty arm.
    fn complete(&self) -> bool {
        let mut groups = vec![(self.0.as_slice(), 0)];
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
            if head.determined {
                if depth == 0
                    || head.arity != 2
                    || head.arm >= 2
                    || !group.iter().all(|p| p.via.get(depth) == Some(&head))
                {
                    return false;
                }
                groups.push((group, depth + 1));
                continue;
            }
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

    pub fn len(&self) -> usize {
        self.0.len()
    }

    pub fn iter(&self) -> impl ExactSizeIterator<Item = &Path<T>> {
        self.0.iter()
    }

    /// Updating an answer must never change the choice tree.
    pub fn values_mut(&mut self) -> impl Iterator<Item = &mut T> {
        self.0.iter_mut().map(|p| &mut p.value)
    }

    /// Produce a separate result for each path, preserving its key.
    pub fn try_map<U, E>(
        &self,
        mut f: impl FnMut(&Path<T>) -> Result<U, E>,
    ) -> Result<Paths<U>, E> {
        self.0
            .iter()
            .map(|p| {
                Ok(Path {
                    via: p.via.clone(),
                    value: f(p)?,
                })
            })
            .collect::<Result<_, E>>()
            .map(Paths)
    }

    /// Match the whole ordered key lists before zipping any values.
    pub fn pair<'a, U>(
        &'a self,
        other: &'a Paths<U>,
    ) -> Option<impl Iterator<Item = (&'a T, &'a U)>> {
        if !self
            .0
            .iter()
            .map(|p| &p.via)
            .eq(other.0.iter().map(|p| &p.via))
        {
            return None;
        }
        Some(
            self.0
                .iter()
                .zip(&other.0)
                .map(|(a, b)| (&a.value, &b.value)),
        )
    }

    /// A reader for the straight language must never pick a favourite
    /// arm, even in the presence of an incomplete family.
    pub fn single(&self) -> Option<&T> {
        match &self.0[..] {
            [p] if p.via.is_empty() => Some(&p.value),
            _ => None,
        }
    }

    #[cfg(test)]
    pub fn single_mut(&mut self) -> &mut T {
        let [p] = self.0.as_mut_slice() else {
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
            None => self.0.serialize(s),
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
            determined: false,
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
        for p in &mut other.0[..2] {
            p.via[1].test = edge(18, 0).test;
        }
        assert!(other.complete());
        assert!(a.pair(&other).is_none());
        assert!(a.pair(&Paths::straight(5)).is_none());
        assert!(Paths::straight(5).pair(&a).is_none());
    }

    #[test]
    fn an_implied_arm_is_the_only_continuation_at_its_prefix() {
        let mut paths = family();
        let fixed = Choice {
            determined: true,
            ..edge(17, 1)
        };
        paths.0[2].via.push(fixed);
        assert!(paths.complete());
        let edits: &[fn(&mut Vec<Path<usize>>)] = &[
            |v| v[2].via[1].arity = 3,
            |v| v[2].via[1].arm = 2,
            |v| v[2].via[1].determined = false,
            |v| v[0].via[1].determined = true,
            |v| v[1].via[1].determined = true,
            |v| v[0].via[0].determined = true,
        ];
        for change in edits {
            let mut a = paths.try_map(|p| Ok::<_, ()>(p.value)).unwrap();
            change(&mut a.0);
            assert!(Paths::try_from(a.0).is_err());
        }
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
            change(&mut a.0);
            assert!(Paths::try_from(a.0).is_err());
        }
    }
}
