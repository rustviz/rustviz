//! A change can cut a sibling stroke without putting a dot there.
//! For example a root loan affects every field. A move out of the
//! first field stops the whole but leaves the second field alone.
//! Express the stops in terms of actual marks, before placement.
use super::*;
use history::Subject;
use std::collections::BTreeSet;

impl Book<'_> {
    pub(super) fn bends(&mut self) {
        let b = &mut self.body;
        if b.groups.families.is_empty() {
            return;
        }
        let joined: BTreeSet<_> = b
            .moments
            .iter()
            .filter_map(|m| match m.arrow.as_ref()?.word.fact {
                Fact::Direct(_, end) => Some(end),
                _ => None,
            })
            .collect();
        let mut ends = self.releases.iter().copied().peekable();
        for (i, e) in self.h.events.iter().enumerate() {
            let mut mark = |place: Subject, fact: Fact, change: Bend, root: Option<Brush>| {
                let Some(family) = b.groups.families.get(&place.slot) else {
                    return;
                };
                for &column in family {
                    if !place.overlaps(b.groups.place(column), &self.f.bindings[place.slot].members)
                    {
                        continue;
                    }
                    let change = match root {
                        Some(brush) if column == place.slot => Bend::Occupancy(brush),
                        // A store can restore its destination while an
                        // intervening prefix still lacks a different field.
                        Some(_)
                            if place.field.is_some()
                                && !self.h.parts.remaining[&i]
                                    .iter()
                                    .any(|p| Some(p.index) == b.groups.place(column).field) =>
                        {
                            Bend::Occupancy(Brush::Missing)
                        }
                        _ => change,
                    };
                    b.bends.entry(column).or_default().push((fact, change));
                }
            };
            let fact = Fact::Event(i);
            match &e.action {
                Enter { slot } => mark(
                    Subject::root(*slot),
                    fact,
                    Bend::Occupancy(if self.f.bindings[*slot].fields_mutable() {
                        Brush::Full
                    } else {
                        Brush::Double
                    }),
                    Some(held(self.f, *slot)),
                ),
                Empty { slot } => mark(
                    Subject::root(*slot),
                    fact,
                    Bend::Occupancy(Brush::Missing),
                    None,
                ),
                Write { target, .. } | WriteField { target, .. } => {
                    let field = e.action.destination_field();
                    // A field write repairs the root exactly when no
                    // sibling is still missing. Otherwise still date
                    // the cut on the root. Two marks on the same row
                    // can enclose only a faded stretch of that line.
                    let full = field.is_none()
                        || self.h.parts.remaining[&i].len()
                            == self.f.bindings[target.slot].members.len();
                    mark(
                        target.subject(field),
                        Fact::Event(i),
                        Bend::Occupancy(if self.f.bindings[target.slot].fields_mutable() {
                            Brush::Full
                        } else {
                            Brush::Double
                        }),
                        Some(if full {
                            held(self.f, target.slot)
                        } else {
                            Brush::Missing
                        }),
                    );
                }
                Read {
                    source,
                    field,
                    mode: Mode::Move,
                    ..
                } => {
                    mark(
                        source.subject(field.as_ref()),
                        fact,
                        Bend::Occupancy(Brush::Missing),
                        None,
                    );
                }
                Borrow {
                    source,
                    field,
                    access,
                    ..
                } => {
                    mark(
                        source.subject(field.as_ref()),
                        fact,
                        Bend::Loan {
                            entering: true,
                            exclusive: access.kind == BorrowKind::Mutable,
                        },
                        None,
                    );
                }
                _ => {}
            }
            while let Some(id) = ends.next_if(|&id| self.h.shared.ends[id].at(&self.h.turns).0 == i)
            {
                let issue = self.h.shared.ends[id].issue;
                let Borrow { access, .. } = self.h.events[issue].action else {
                    unreachable!()
                };
                // A joined loan lasts through the last input, even
                // if it has its own arrow on an earlier track.
                let at = if let Some(Holder::Storage { slot, .. }) =
                    self.h.shared.ends[id].last().map(|u| u.by)
                {
                    Fact::End(slot)
                } else if joined.contains(&id) {
                    Fact::Event(i - 1)
                } else {
                    Fact::Release(id)
                };
                mark(
                    self.h.shared.loans[&issue].place(),
                    at,
                    Bend::Loan {
                        entering: false,
                        exclusive: access.kind == BorrowKind::Mutable,
                    },
                    None,
                );
            }
        }
    }
}

impl Body {
    // The common order can be measured before layout by levels,
    // or after layout by pixels. Only order and coincidence matter.
    pub(in crate::steps::page) fn family_stops(
        &mut self,
        dates: &BTreeMap<Fact, usize>,
        stops: &mut [BTreeMap<usize, Option<Brush>>],
    ) {
        // Every family begins and ends with the owner. Only actual
        // occurrences have dots. Other changes simply cut the line.
        for (s, mut bends) in std::mem::take(&mut self.bends) {
            if self.omitted.contains(&s) {
                continue;
            }
            let parent = self.groups.place(s).slot;

            let top = *stops[parent].first_key_value().unwrap().0;
            let mut paints = BTreeMap::from([(top, Some(Brush::Missing))]);
            // Simultaneous ends can be drawn at different heights.
            // A joined end is on the last input. An earlier issue
            // can still have a separate end dot below it. Count on
            // the actual tracks, preserving order within a track.
            bends.sort_by_key(|(fact, _)| dates[fact]);
            let mut base = Brush::Missing;
            let mut readers = 0usize;
            let mut writers = 0usize;
            for (fact, bend) in bends {
                match bend {
                    Bend::Occupancy(state) => base = state,
                    Bend::Loan {
                        entering,
                        exclusive,
                    } => {
                        let count = if exclusive {
                            &mut writers
                        } else {
                            &mut readers
                        };
                        if entering {
                            *count += 1
                        } else {
                            *count -= 1
                        }
                    }
                }
                let brush = if writers != 0 {
                    Brush::Missing
                } else if readers != 0 && base == Brush::Full {
                    Brush::Double
                } else {
                    base
                };
                paints.insert(dates[&fact], Some(brush));
            }
            paints.insert(dates[&Fact::End(parent)], None);
            for y in stops[s].keys() {
                // Even a read which did not change the state has to
                // interrupt the stroke on the column which supplied it.
                let brush = *paints.range(..=y).next_back().unwrap().1;
                paints.entry(*y).or_insert(brush);
            }
            stops[s] = paints;
        }
    }
}
