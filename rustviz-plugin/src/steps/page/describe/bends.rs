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
        let mut mark = |place: Subject, fact: Fact, change: Bend| {
            let Some(family) = b.groups.families.get(&place.slot) else {
                return;
            };
            for &column in family {
                if !place.overlaps(b.groups.place(column)) {
                    continue;
                }
                b.bends.entry(column).or_default().push((fact, change));
            }
        };
        let mut ends = self.releases.iter().copied().peekable();
        for (i, e) in self.h.events.iter().enumerate() {
            let fact = Fact::Event(i);
            match &e.action {
                Enter { slot } => mark(
                    Subject::root(*slot),
                    fact,
                    Bend::Occupancy(held(self.f, *slot)),
                ),
                Empty { slot } => mark(Subject::root(*slot), fact, Bend::Occupancy(Brush::Missing)),
                Write { target, input } => {
                    // The dot for the whole receipt belongs to the
                    // transfer of the operand which provided it.
                    let at = if let Input::From(k) = *input {
                        Fact::Event(k)
                    } else {
                        fact
                    };
                    mark(
                        Subject::root(target.slot),
                        at,
                        Bend::Occupancy(held(self.f, target.slot)),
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
                    );
                }
                _ => {}
            }
            while let Some(id) = ends.next_if(|&id| self.h.shared.ends[id].after == i) {
                let issue = self.h.shared.ends[id].issue;
                let Borrow { access, .. } = self.h.events[issue].action else {
                    unreachable!()
                };
                // A joined loan lasts through the last input, even
                // if it has its own arrow on an earlier track.
                let at = if joined.contains(&id) {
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
                );
            }
        }
    }
}
