//! Rebuild visit-local dates from the retained dots. Combining
//! captions can replace a release fact, but cannot change the order
//! of two payments on one column of a visit. See 90-joined.md.
use super::*;
use crate::steps::words::Stretch;

pub(in crate::steps::page) struct Walk {
    columns: Vec<Inside>,
    pending: Vec<VecDeque<Vec<Fact>>>,
    dates: BTreeMap<Fact, usize>,
}

impl Walk {
    pub(super) fn read(body: &mut Body) -> Self {
        let columns = body
            .columns
            .iter_mut()
            .map(|c| {
                let mut inside = std::mem::take(&mut c.inside);
                if c.result() {
                    let mut w = c.heading[0].clone();
                    let fact = match w.claim {
                        Claim::ResultColumn { name, keyword, .. } => {
                            Stretch::Waiting { name, keyword }
                        }
                        Claim::TestColumn { call, keyword } => Stretch::Subject { call, keyword },
                        _ => unreachable!(),
                    };
                    w.claim = Claim::Between(c.label.clone(), fact);
                    inside.initial = Some(w);
                }
                inside
            })
            .collect();
        let mut pending = vec![VecDeque::new(); body.columns.len()];
        for m in &body.moments {
            for (i, dot) in m.dots.iter().enumerate() {
                let mut dates: Vec<_> = dot.dates().collect();
                if let Some(a) = m.arrow.as_ref().filter(|_| i == 0) {
                    // A last argument may date the end of a restriction
                    // on an earlier argument's column.
                    dates.extend(a.returns.iter().map(|&(_, k)| Fact::Release(k)));
                }
                pending[dot.slot].push_back(dates);
            }
        }
        Self {
            columns,
            pending,
            dates: BTreeMap::new(),
        }
    }

    pub(in crate::steps::page) fn measure(&mut self, slot: Slot, y: usize) {
        for key in self.pending[slot].pop_front().expect("extra payment") {
            self.dates.insert(key, y);
        }
    }
}

// One current occupant per column and visit. A move is a
// single answer, even when different calls took the value.
fn combine(previous: &mut Claim, next: &Claim) -> bool {
    if previous == next {
        return true;
    }
    let (Claim::Between(_, prior), Claim::Between(_, next)) = (previous, next) else {
        return false;
    };
    // A first obstruction is likewise certain if one occurs
    // everywhere, including when the conflicting actions differ.
    let (lines, date) = match (prior, next) {
        (
            Stretch::Moved { lines, call },
            Stretch::Moved {
                lines: at,
                call: into,
            },
        ) => {
            if call != into {
                *call = None;
            }
            (lines, at[0])
        }
        (
            Stretch::Borrow { access, until },
            Stretch::Borrow {
                access: mode,
                until: end,
            },
        ) if access == mode => (until, end[0]),
        (prior @ Stretch::Conflict(..), Stretch::Conflict(_, line)) => {
            let Stretch::Conflict(_, first) = prior else {
                unreachable!()
            };
            let mut dates = vec![*first, *line];
            dates.sort_unstable();
            dates.dedup();
            *prior = Stretch::Blocked(dates);
            return true;
        }
        (Stretch::Blocked(lines), Stretch::Conflict(_, date)) => (lines, *date),
        _ => return false,
    };
    if let Err(i) = lines.binary_search(&date) {
        lines.insert(i, date);
    }
    true
}

impl Branches {
    pub(in crate::steps::page) fn words(
        &self,
        slot: Slot,
        ways: Ways,
        rows: &[layout::Row],
        start: usize,
        end: usize,
    ) -> Vec<Word> {
        let mut words: Vec<Word> = vec![];
        for (i, v) in self.walks.iter().enumerate() {
            let bit = 1 << i;
            if ways & bit == 0 {
                continue;
            }
            let Some(column) = v.columns.get(slot) else {
                // The control leg explains the choice itself.
                assert!(self.legs.contains_key(&ways));
                return vec![];
            };
            debug_assert!(v.pending[slot].is_empty());
            let mut w = column.word(&v.dates, rows, start, end);
            if let Some(prior) = words
                .iter_mut()
                .find_map(|u| combine(&mut u.claim, &w.claim).then_some(u))
            {
                let Fact::Along(_, support) = &mut prior.fact else {
                    unreachable!()
                };
                *support |= bit;
                for site in w.pieces {
                    if !prior.pieces.contains(&site) {
                        prior.pieces.push(site);
                    }
                }
            } else {
                w.fact = Fact::Along(slot, bit);
                words.push(w);
            }
        }
        assert!(!words.is_empty());
        if words.len() == 1 {
            return words;
        }
        // A possible move already says why the holding isn't
        // certain. Do not append an unqualified possession.
        words
            .into_iter()
            .filter_map(|mut w| {
                let Claim::Between(name, fact) = w.claim else {
                    unreachable!()
                };
                if matches!(fact, Stretch::Full(_)) {
                    return None;
                }
                w.claim = Claim::Possible(name, fact);
                Some(w)
            })
            .collect()
    }
}
