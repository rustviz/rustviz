//! Sparse columns. A bit identifies one row, even when two rows
//! traverse precisely the same text. Repetition *within* one row
//! must be accounted for in the key before forming a column.
use super::{BTreeMap, BTreeSet, Result, Ways};
use anyhow::{ensure, Context};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct Row(pub usize);

impl Row {
    pub fn bit(self) -> Ways {
        1 << self.0
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct On<T> {
    pub ways: Ways,
    entries: Vec<T>,
}

impl<T> Default for On<T> {
    fn default() -> Self {
        Self {
            ways: 0,
            entries: vec![],
        }
    }
}

impl<T> On<T> {
    // The index of a present row is the number of present
    // predecessors. There is never a value for an absent row.
    fn index(&self, bit: Ways) -> usize {
        (self.ways & (bit - 1)).count_ones() as usize
    }

    pub fn put(&mut self, row: Row, value: T) -> Result<()> {
        let bit = row.bit();
        ensure!(self.ways & bit == 0, "repeated occurrence on row {}", row.0);
        self.entries.insert(self.index(bit), value);
        self.ways |= bit;
        Ok(())
    }

    pub fn get(&self, row: Row) -> Option<&T> {
        let bit = row.bit();
        (self.ways & bit != 0).then(|| &self.entries[self.index(bit)])
    }

    pub fn iter(&self) -> impl ExactSizeIterator<Item = (Row, &T)> {
        let mut left = self.ways;
        self.entries.iter().map(move |v| {
            let row = Row(left.trailing_zeros() as usize);
            left &= left - 1;
            (row, v)
        })
    }

    pub fn into_rows(self) -> impl ExactSizeIterator<Item = (Row, T)> {
        let mut left = self.ways;
        self.entries.into_iter().map(move |v| {
            let row = Row(left.trailing_zeros() as usize);
            left &= left - 1;
            (row, v)
        })
    }

    // Move out a shared contribution only after checking it
    // over the whole of its own support.
    pub fn common(self, expected: Ways) -> Result<T>
    where
        T: PartialEq,
    {
        ensure!(self.ways == expected, "wrong support for a common part");
        let mut entries = self.entries.into_iter();
        let one = entries.next().context("empty contribution")?;
        ensure!(
            entries.all(|x| x == one),
            "different values of a common part"
        );
        Ok(one)
    }

    /// A categorical claim needs every crossing. A mark on
    /// just one of them can still carry a categorical claim.
    pub fn supporting(&self, mut holds: impl FnMut(Row, &T) -> bool) -> Ways {
        self.iter()
            .filter(|&(r, v)| holds(r, v))
            .map(|(r, _)| r.bit())
            .fold(0, |a, b| a | b)
    }

    /// Does every arrival justify this very same contraction?
    /// A dissenting arrival keeps the operations separate.
    pub fn unanimous<U: Eq>(&self, mut propose: impl FnMut(Row, &T) -> Option<U>) -> Option<U> {
        let mut proposals = self.iter().map(|(r, v)| propose(r, v));
        let proposal = proposals.next()??;
        proposals
            .all(|alt| alt.as_ref() == Some(&proposal))
            .then_some(proposal)
    }

    pub fn map<U>(&self, mut f: impl FnMut(Row, &T) -> U) -> On<U> {
        On {
            ways: self.ways,
            entries: self.iter().map(|(r, v)| f(r, v)).collect(),
        }
    }

    /// The domain of each reason is a separate projection.
    /// A row can say several things under distinct keys.
    pub fn partition<'a, K: Ord, V, I>(
        &'a self,
        mut parts: impl FnMut(Row, &'a T) -> I,
    ) -> Result<BTreeMap<K, On<V>>>
    where
        I: IntoIterator<Item = (K, V)>,
    {
        let mut columns = BTreeMap::<K, On<V>>::new();
        for (r, t) in self.iter() {
            for (k, v) in parts(r, t) {
                columns.entry(k).or_default().put(r, v)?;
            }
        }
        Ok(columns)
    }
}

/// One verb applies to exactly these subjects. Callers provide
/// one entry per declaration or call in the desired reading order.
/// A projection can delete or identify classes by restricting
/// their visits, never simply by forgetting the visits.
#[derive(Debug, PartialEq, Eq)]
pub(super) struct Group<M, T> {
    pub mode: M,
    pub support: Ways,
    pub names: Vec<T>,
}

pub(super) fn conjoin<M: Copy + Ord, T>(
    terms: impl IntoIterator<Item = (M, Ways, T)>,
) -> Vec<Group<M, T>> {
    let mut indices = BTreeMap::new();
    let mut out = Vec::new();
    for (mode, support, name) in terms {
        if support == 0 {
            continue;
        }
        let i = *indices.entry((mode, support)).or_insert_with(|| {
            let i = out.len();
            out.push(Group {
                mode,
                support,
                names: vec![],
            });
            i
        });
        out[i].names.push(name);
    }
    out
}

/// Extend the consecutive pairs of all rows to a single order.
/// The first appearance of a key, in written arm order, breaks
/// ties. Extra edges between the same two positions are harmless.
/// No row serves as the template for another.
pub(super) fn align<K: Ord, T>(
    rows: impl IntoIterator<Item = (Row, Vec<(K, T)>)>,
) -> Result<Vec<(K, On<T>)>> {
    #[derive(Default)]
    struct Links {
        next: Vec<usize>,
        count: usize,
    }

    let mut index = BTreeMap::<K, usize>::new();
    let mut links = Vec::<Links>::new();
    let mut cells = Vec::<On<T>>::new();
    let mut seen = 0;
    for (row, word) in rows {
        ensure!(seen & row.bit() == 0, "repeated row");
        seen |= row.bit();
        let mut previous: Option<usize> = None;
        for (key, value) in word {
            let i = *index.entry(key).or_insert_with(|| {
                let i = links.len();
                links.push(Links::default());
                cells.push(On::default());
                i
            });
            cells[i].put(row, value)?;
            if let Some(p) = previous {
                links[p].next.push(i);
                links[i].count += 1;
            }
            previous = Some(i);
        }
    }
    let mut keys = std::iter::repeat_with(|| None)
        .take(index.len())
        .collect::<Vec<_>>();
    for (key, i) in index {
        keys[i] = Some(key);
    }
    let mut ready = links
        .iter()
        .enumerate()
        .filter_map(|(i, e)| (e.count == 0).then_some(i))
        .collect::<BTreeSet<_>>();
    let mut order = Vec::with_capacity(cells.len());
    while let Some(i) = ready.pop_first() {
        let key = keys[i]
            .take()
            .context("a second position for one occurrence")?;
        order.push((key, std::mem::take(&mut cells[i])));
        for j in std::mem::take(&mut links[i].next) {
            links[j].count -= 1;
            if links[j].count == 0 {
                ready.insert(j);
            }
        }
    }
    ensure!(
        order.len() == links.len(),
        "inconsistent orders across rows"
    );
    Ok(order)
}
