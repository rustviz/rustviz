//! The written scaffold before assigning a single height. Every
//! date has exactly one enclosing list. An arm has an entrance
//! even with neither an operation nor a live column in its body.
use super::*;
use position::{Leg, Span};

#[derive(Default)]
pub(super) struct Structure {
    pub main: Vec<Date>,
    // Store departures in reverse declaration order, together
    // with the inverse for storage, losses and destruction.
    pub closes: BTreeMap<Date, Vec<Slot>>,
    // A jump abandons several lexical blocks. A binding has
    // one actual departure on each visit which leaves it.
    pub closing: BTreeMap<Slot, On<Date>>,
    pub forks: BTreeMap<Span, Choice>,
    pub arms: BTreeMap<Leg, Vec<Date>>,
}

pub(super) struct Choice {
    pub split: Date,
    pub joined: Date,
    pub entrances: Vec<Date>,
}

impl Structure {
    pub fn departure(&self, row: Row, slot: Slot) -> Option<Date> {
        self.closing.get(&slot)?.get(row).copied()
    }

    pub fn collect(t: &Table<'_>) -> Result<Self> {
        use Operation::*;
        let mut s = Structure::default();
        for (date, c) in t.columns.iter().enumerate() {
            let pos = c.position;
            match pos.role {
                Close(_) | LeaveScope(..) => {
                    let slots = t
                        .together(date, |_, h, k| {
                            let Local::Close(i) = k else { return None };
                            Some(h.closes[i].slots.iter().rev().copied().collect::<Vec<_>>())
                        })
                        .context("different departures at one close")?;
                    for &slot in &slots {
                        let visits = s.closing.entry(slot).or_default();
                        for (row, _) in c.visits.iter() {
                            visits.put(row, date).context("ambiguous storage close")?;
                        }
                    }
                    s.closes.insert(date, slots);
                }
                Split(k) => {
                    let n = t
                        .together(date, |_, h, x| {
                            let Local::Split(i) = x else { return None };
                            Some(h.turns[i].fork.arms.len())
                        })
                        .context("different choices on one switch")?;
                    ensure!(
                        s.forks
                            .insert(
                                k,
                                Choice {
                                    split: date,
                                    joined: usize::MAX,
                                    entrances: vec![usize::MAX; n]
                                }
                            )
                            .is_none(),
                        "repeated fork"
                    );
                }
                Entrance((k, i)) => {
                    let fork = s.forks.get_mut(&k).context("missing fork")?;
                    let at = fork.entrances.get_mut(i).context("extra arm")?;
                    ensure!(*at == usize::MAX, "repeated arm");
                    *at = date;
                }
                Join(k) => {
                    let fork = s.forks.get_mut(&k).context("join without fork")?;
                    ensure!(fork.joined == usize::MAX, "repeated join");
                    fork.joined = date;
                }
                _ => {}
            }
            match pos.leg {
                Some(leg) => s.arms.entry(leg).or_default().push(date),
                None => s.main.push(date),
            }
        }
        for (&k, fork) in &s.forks {
            let all = t.crossing(fork.split);
            ensure!(
                fork.joined < t.columns.len() && t.crossing(fork.joined) == all,
                "incomplete join"
            );
            let mut covered = 0;
            for (i, &start) in fork.entrances.iter().enumerate() {
                ensure!(
                    fork.split < start && start < fork.joined,
                    "arm outside choice"
                );
                let here = t.crossing(start);
                ensure!(here & covered == 0, "two arms on one visit");
                covered |= here;
                for &d in &s.arms[&(k, i)] {
                    let expected = if let Join(inner) = t.columns[d].position.role {
                        t.crossing(s.forks[&inner].split)
                    } else {
                        t.continuing(here, start, d)
                    };
                    ensure!(
                        start <= d && d < fork.joined && t.crossing(d) == expected,
                        "a position on only part of an arm: {:?}",
                        t.columns[d].position
                    );
                }
            }
            ensure!(covered == all, "entrances do not partition their split");
        }
        Ok(s)
    }

    /// For one structured piece all top-level operations have
    /// the same domain. Callers with several pieces set their
    /// own boundaries, including transfers without a return.
    pub fn single_piece(&self, t: &Table<'_>) -> Result<()> {
        let all = t.rows().fold(0, |a, (r, _)| a | r.bit());
        for &d in &self.main {
            ensure!(
                all == t.crossing(d),
                "only part of the common domain at {:?}",
                t.columns[d].position
            );
        }
        Ok(())
    }
}
