//! Every dot carries the local obligations assigned to it by
//! the table. Anchor each of them at its measured height.
use super::*;
use crate::steps::words::Stretch;

pub(in crate::steps::page) struct Walk {
    columns: Vec<Inside>,
    dates: BTreeMap<Fact, usize>,
}

impl Walk {
    pub(super) fn read(body: &mut Body, first: usize) -> Self {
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
                        Claim::StoreColumn { pointer, keyword } => {
                            Stretch::WaitingToStore { pointer, keyword }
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
        Self {
            columns,
            // The receipt is older than all measured heights on this walk.
            dates: (0..first).map(|id| (Fact::Event(id), 0)).collect(),
        }
    }

    pub(in crate::steps::page) fn measure(&mut self, facts: &[Fact], y: usize) {
        for &key in facts {
            if let Some(other) = self.dates.insert(key, y) {
                assert_eq!(other, y, "one fact at two heights");
            }
        }
    }
}

// One current occupant per column and visit. A move is a
// single answer, even when different calls took the value.
fn combine(previous: &mut Claim, next: &Claim) -> bool {
    if previous == next && !matches!(previous, Claim::Between(_, Stretch::Conflict(_))) {
        return true;
    }
    let (Claim::Between(_, prior), Claim::Between(_, next)) = (previous, next) else {
        return false;
    };
    // A first obstruction is likewise certain if one occurs
    // everywhere, including when the conflicting actions differ.
    let (lines, date) = match (prior, next) {
        (
            Stretch::Moved { moves, call },
            Stretch::Moved {
                moves: next,
                call: into,
            },
        ) => {
            if call != into {
                *call = None;
            }
            moves.occurred.on |= next.occurred.on;
            moves.vacant |= next.vacant;
            (&mut moves.lines, next.lines[0])
        }
        (
            Stretch::Borrow { access, until },
            Stretch::Borrow {
                access: mode,
                until: end,
            },
        ) if access == mode && !until.is_empty() && !end.is_empty() => (until, end[0]),
        (Stretch::Conflict(here), Stretch::Conflict(more)) => {
            here.acts.extend_from_slice(&more.acts);
            return true;
        }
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
        let mut moved = BTreeSet::new();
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
            let mut w = column.word(&v.dates, rows, start, end);
            match &mut w.claim {
                Claim::Between(_, Stretch::Conflict(facts)) => facts.arrivals = ways,
                Claim::Between(_, Stretch::Moved { moves, .. }) => {
                    moved.insert(w.pieces[1].bounds());
                    moves.occurred.arrivals = ways;
                    moves.occurred.on &= ways;
                    moves.vacant = bit;
                }
                _ => {}
            }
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
        if !moved.is_empty() {
            let previous = self.earlier.moved(slot, ways, &moved, |i, k| {
                self.walks[i]
                    .dates
                    .get(&Fact::Event(k))
                    .is_some_and(|&y| y <= start)
            });
            for w in &mut words {
                if let Claim::Between(_, Stretch::Moved { moves, .. }) = &mut w.claim {
                    moves.occurred.on |= previous;
                }
            }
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
