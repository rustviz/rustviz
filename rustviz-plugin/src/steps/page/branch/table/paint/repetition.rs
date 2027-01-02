//! A cut changes the incidence of every column, even one
//! untouched by the loop. Keep the table's dates and levels
//! within each part. Transfer through the actual entry relation
//! at a return, never by intersecting the two sets of leaves.
use super::super::super::repeat::{self, BackEdge, Dispatch, Repeat, Visit};
use super::*;
use crate::steps::{loops::Syntax, words::BorrowKind};

fn received(h: &History, f: &Function, s: Slot) -> Brush {
    let state = repeat::state(h, s, h.first());
    let mut brush = match state {
        State::Full(k)
            if h.shared
                .references
                .get(&k)
                .is_some_and(|r| r.lost.is_some_and(|l| l.before(h.first()))) =>
        {
            Brush::Missing
        }
        State::Full(_) if f.bindings[s].mutable => Brush::Full,
        State::Full(_) => Brush::Double,
        _ => Brush::Missing,
    };
    for k in h
        .shared
        .ends
        .iter()
        .map(|e| e.issue)
        .chain(h.shared.suspended.keys().copied())
        .filter(|&k| k < h.first())
    {
        if let Action::Borrow { source, access, .. } = h.events[k].action {
            if source.slot == s {
                brush = brush.meet(if access.kind == BorrowKind::Mutable {
                    Brush::Missing
                } else {
                    Brush::Double
                });
            }
        }
    }
    brush
}

impl Page<'_, '_> {
    pub(super) fn repeated(&mut self, file: &File, s: &Syntax) -> Result<Trail> {
        let t = self.table;
        let mut entries = BTreeMap::<usize, Ways>::new();
        for (row, a) in t.rows() {
            *entries.entry(a.entry).or_default() |= row.bit();
        }
        let initial = entries[&0];
        let mut pieces = vec![];
        let mut heads = 0;
        let mut leaving = 0;
        let mut start = BTreeMap::new();
        let brace = Site {
            first: s.body.last,
            start: s.body.end - 1,
            ..s.body
        };
        let mut returns = BTreeMap::<usize, BackEdge>::new();
        for (row, a) in t.rows().filter(|(_, a)| a.entry != 0) {
            let h = a.history;
            heads |= row.bit();
            pieces.push(Visit { h, bit: row.bit() });
            for (slot, b) in self.f.bindings.iter().enumerate() {
                if b.scope != self.f.body.block || b.token.start >= s.statement.start {
                    continue;
                }
                let ink = received(h, self.f, slot);
                self.strokes[row.0][slot] = Some(ink);
                let common = start.entry(slot).or_insert(Brush::Full);
                *common = common.meet(ink);
            }
            if let Some(to) = t.destinations[row.0] {
                let site = h
                    .piece
                    .as_ref()
                    .unwrap()
                    .departure
                    .map_or(brace, |d| d.site);
                let edge = returns.entry(site.start).or_default();
                edge.ways |= row.bit();
                edge.next |= entries[&to];
            } else {
                leaving |= row.bit();
            }
        }
        for site in s.continues.iter().chain([&brace]) {
            if let Some(edge) = returns.get_mut(&site.start) {
                edge.reasons = repeat::reasons(self.f, s, &pieces, *site, edge);
            }
        }
        // Alignment orders each entry internally. The prologue
        // need not share any positions with the other entries.
        let (initials, rest): (Vec<_>, Vec<_>) = t
            .structure
            .main
            .iter()
            .copied()
            .partition(|&d| t.crossing(d) & initial != 0);
        let mut root = self.trail(&initials, initial, file)?;
        let mut after = vec![];
        let (dispatch, body) = if let Some(test) = s.test {
            let (&span, fork) = t
                .structure
                .forks
                .iter()
                .find(|(_, c)| t.fork(c.split).is_ok_and(|v| v.test == test))
                .context("no while split")?;
            let before = rest
                .iter()
                .position(|&d| d == fork.split)
                .context("nested loop test")?;
            let joined = rest
                .iter()
                .position(|&d| d == fork.joined)
                .context("no end of while")?;
            let test_walk = self.trail(&rest[..before], heads, file)?;
            let skip = t.crossing(fork.entrances[1]);
            let body = self.trail(&t.structure.arms[&(span, 0)], heads & !skip, file)?;
            after.extend_from_slice(&t.structure.arms[&(span, 1)]);
            after.extend_from_slice(&rest[joined + 1..]);
            (
                Some(Dispatch {
                    row: test.last,
                    test: test_walk,
                    skip,
                }),
                body,
            )
        } else {
            // A break resumes outside all the arms enclosing the
            // jump. A structural join still closes such an arm,
            // even if every leaf departed.
            let split = rest
                .iter()
                .position(|&d| {
                    t.crossing(d) == leaving
                        && t.continuing(heads, 0, d) & leaving == 0
                        && !matches!(t.columns[d].position.role, Operation::Join(_))
                })
                .unwrap_or(rest.len());
            after.extend_from_slice(&rest[split..]);
            (None, self.trail(&rest[..split], heads, file)?)
        };
        let leave = (leaving != 0)
            .then(|| self.trail(&after, leaving, file))
            .transpose()?;
        for (r, _) in t.rows().filter(|(r, _)| r.bit() & leaving == 0) {
            for &slot in start.keys() {
                self.strokes[r.0][slot]
                    .take()
                    .context("missing carrier at loop boundary")?;
            }
        }
        let repeat = Repeat {
            keyword: s.keyword,
            brace,
            dispatch,
            leave,
            returns,
            start,
            body,
        };
        for part in repeat.parts() {
            for (&slot, &width) in &part.widths {
                let n = root.widths.entry(slot).or_default();
                *n = (*n).max(width);
            }
        }
        root.stages.push(Stage::Repeat(Box::new(repeat)));
        Ok(root)
    }
}
