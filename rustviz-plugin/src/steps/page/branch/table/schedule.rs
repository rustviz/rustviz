//! A level has one anchor, its original constituents and the
//! contacts with each column. At a contact the roles changing
//! the ink can have fewer visits than the stroke crossing it.
use super::*;
use marks::{Port, Shape};
use payments::Reason;
use stops::Stop::{self, *};

#[derive(Default)]
pub(super) struct Schedule {
    // In evaluation order, before sharing a level. Removing the
    // parts absent on a visit gives the local writer its work.
    pub parts: Vec<Stop>,
    pub at: BTreeMap<Date, Vec<Level>>,
    pub carrier: BTreeMap<Stop, Stop>,
}

pub(super) struct Level {
    pub anchor: Stop,
    pub parts: Vec<Stop>,
    pub columns: BTreeMap<Port, Contact>,
}

#[derive(Default, Debug, PartialEq, Eq)]
pub(super) struct Contact {
    pub dots: Ways,
    // A loss in this column caused by an action in another.
    pub lost: Ways,
    // A direct borrow can be restored by a later input.
    pub restored: Ways,
}

impl Contact {
    // An absent charge leaves the old state, including the absence
    // of a stroke, unchanged. Measure the result on every arrival.
    pub fn outgoing<T>(
        &self,
        passing: Ways,
        mut before: impl FnMut(Row) -> T,
        mut pay: impl FnMut(Row) -> Result<T>,
    ) -> Result<On<T>> {
        let mut left = passing;
        let charged = self.dots | self.lost | self.restored;
        ensure!(charged & !passing == 0, "charge outside the stroke");
        let mut out = On::default();
        while left != 0 {
            let row = Row(left.trailing_zeros() as usize);
            let value = if charged & row.bit() == 0 {
                before(row)
            } else {
                pay(row)?
            };
            out.put(row, value)?;
            left &= left - 1;
        }
        Ok(out)
    }
}

impl Stop {
    pub fn at(self) -> Date {
        match self {
            Ordinary(d) | Payment(d, _) | Departure(d, _) => d,
        }
    }
}

impl Level {
    fn new(anchor: Stop) -> Self {
        Self {
            anchor,
            parts: vec![],
            columns: BTreeMap::new(),
        }
    }

    fn dot(&mut self, p: Port, ways: Ways) {
        match p {
            Port::Binding(_) | Port::Saved(_) | Port::Tested(_) | Port::Temporary(_) => {
                self.columns.entry(p).or_default().dots |= ways;
            }
            Port::Build(_) | Port::Function(_) | Port::Caller | Port::Literal => {}
        }
    }

    fn add(&mut self, t: &Table<'_>, part: Stop) {
        self.parts.push(part);
        let ways = t.crossing(part.at());
        match part {
            Ordinary(at) => match t.marks.ordinary[&at] {
                Shape::At(p) => self.dot(p, ways),
                Shape::Transfer { from, to, .. } => {
                    self.dot(from, ways);
                    self.dot(to, ways);
                }
            },
            Departure(_, s) => self.dot(Port::Binding(s), ways),
            Payment(d, n) => {
                let end = &t.payments.ends[&d][n];
                if !matches!(end.reason, Reason::Storage(_))
                    && !t.packing.returns.contains_key(&(d, n))
                {
                    self.dot(Port::Binding(end.owner), end.debts.ways);
                    if let Some(p) = end.from {
                        self.dot(p, end.arrows);
                    }
                }
            }
        }
    }
}

impl Table<'_> {
    // At each written position, number the main operation first,
    // then pay simultaneous ends, and close in declaration order
    // reversed. The choice of an anchor never changes this order.
    fn groups(&self) -> Result<Vec<(Stop, Stop)>> {
        let mut out = vec![];
        for d in 0..self.columns.len() {
            if self.marks.ordinary.contains_key(&d) {
                let anchor = self.packing.products.get(&d).copied().unwrap_or(d);
                out.push((Ordinary(d), Ordinary(anchor)));
            }
            for (n, e) in self.payments.ends.get(&d).into_iter().flatten().enumerate() {
                let anchor = if let Reason::Storage(slot) = e.reason {
                    Departure(
                        *self
                            .structure
                            .closing
                            .get(&slot)
                            .context("storage without departure")?,
                        slot,
                    )
                } else if let Some(x) = self.packing.returns.get(&(d, n)) {
                    Ordinary(x.argument)
                } else if self.packing.stem == Some(d) {
                    Payment(d, 0)
                } else {
                    Payment(d, n)
                };
                out.push((Payment(d, n), anchor));
            }
            for names in self.packing.departures.get(&d).into_iter().flatten() {
                for &slot in names {
                    out.push((Departure(d, slot), Departure(d, names[0])));
                }
            }
        }
        Ok(out)
    }
}

impl Schedule {
    pub fn collect(t: &Table<'_>) -> Result<Self> {
        let groups = t.groups()?;
        let mut carrier = groups.iter().copied().collect::<BTreeMap<_, _>>();
        ensure!(
            carrier.len() == groups.len(),
            "two placements for one payment"
        );
        let parts = groups.iter().map(|&(part, _)| part).collect();
        let mut levels = BTreeMap::new();
        let mut order = vec![];
        // A storage end on a departing name can itself belong
        // to a group. Resolve carriers before taking contacts.
        for (part, mut root) in groups {
            if part == root {
                order.push(root);
            }
            let mut chain = vec![part];
            loop {
                let next = *carrier.get(&root).context("incomplete group")?;
                if next == root {
                    break;
                }
                ensure!(chain.len() <= carrier.len(), "cyclic group");
                chain.push(root);
                root = next;
            }
            for p in chain {
                carrier.insert(p, root);
            }
            ensure!(
                t.crossing(root.at()) == t.crossing(part.at())
                    && t.columns[root.at()].position.leg == t.columns[part.at()].position.leg,
                "packing across lists: {part:?} to {root:?}"
            );
            levels
                .entry(root)
                .or_insert_with(|| Level::new(root))
                .add(t, part);
        }
        for (&(p, slot), on) in &t.stops.lost {
            let root = carrier[&p];
            let level = levels.get_mut(&root).unwrap();
            level.columns.entry(Port::Binding(slot)).or_default().lost |= on.ways;
        }
        for (&(date, slot), &ways) in &t.payments.active {
            let root = carrier[&Ordinary(date)];
            let level = levels.get_mut(&root).unwrap();
            level.columns.entry(Port::Binding(slot)).or_default().lost |= ways;
        }
        for (&(date, n), direct) in &t.packing.returns {
            let end = &t.payments.ends[&date][n];
            let root = carrier[&Ordinary(direct.final_input)];
            let level = levels.get_mut(&root).unwrap();
            level
                .columns
                .entry(Port::Binding(end.owner))
                .or_default()
                .restored |= end.debts.ways;
        }
        let mut schedule = Self {
            parts,
            carrier,
            at: BTreeMap::new(),
        };
        for p in order {
            let level = levels.remove(&p).context("lost an anchor")?;
            schedule.at.entry(p.at()).or_default().push(level);
        }
        ensure!(levels.is_empty(), "unanchored payment");
        Ok(schedule)
    }
}
