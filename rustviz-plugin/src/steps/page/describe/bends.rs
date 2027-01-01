//! A change can cut a sibling stroke without putting a dot there.
//! For example a root loan affects every field. A move out of the
//! first field stops the whole but leaves the second field alone.
//! Express the stops in terms of actual marks, before placement.
use super::*;
use history::Subject;
use std::collections::BTreeSet;

#[derive(Default, Clone, Copy)]
struct Occupancy {
    present: bool,
    readers: usize,
    writers: usize,
}

impl Occupancy {
    fn brush(&self, mutable: bool) -> Brush {
        if !self.present || self.writers != 0 {
            Brush::Missing
        } else if !mutable || self.readers != 0 {
            Brush::Double
        } else {
            Brush::Full
        }
    }
}

enum ChangeAt {
    Full(bool),
    Loan { entering: bool, exclusive: bool },
}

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
        let mut axes = vec![Occupancy::default(); b.groups.named()];
        let mut mark = |place: Subject, fact: Fact, change: ChangeAt| {
            let Some(family) = b.groups.families.get(&place.slot) else {
                return;
            };
            for &column in family {
                if !place.overlaps(b.groups.place(column)) {
                    continue;
                }
                let current = &mut axes[column];
                match change {
                    ChangeAt::Full(full) => current.present = full,
                    ChangeAt::Loan {
                        entering,
                        exclusive,
                    } => {
                        let n = if exclusive {
                            &mut current.writers
                        } else {
                            &mut current.readers
                        };
                        if entering {
                            *n += 1
                        } else {
                            *n -= 1
                        }
                    }
                }
                let stroke = current.brush(self.f.bindings[place.slot].mutable);
                b.bends.entry(column).or_default().push((fact, stroke));
            }
        };
        let mut ends = self.releases.iter().copied().peekable();
        for (i, e) in self.h.events.iter().enumerate() {
            let fact = Fact::Event(i);
            match &e.action {
                Enter { slot } => mark(Subject::root(*slot), fact, ChangeAt::Full(true)),
                Empty { slot } => mark(Subject::root(*slot), fact, ChangeAt::Full(false)),
                Write { target, input } => {
                    // The dot for the whole receipt belongs to the
                    // transfer of the operand which provided it.
                    let at = if let Input::From(k) = *input {
                        Fact::Event(k)
                    } else {
                        fact
                    };
                    mark(Subject::root(target.slot), at, ChangeAt::Full(true));
                }
                Read {
                    source,
                    field,
                    mode: Mode::Move,
                    ..
                } => {
                    mark(source.subject(field.as_ref()), fact, ChangeAt::Full(false));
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
                        ChangeAt::Loan {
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
                    ChangeAt::Loan {
                        entering: false,
                        exclusive: access.kind == BorrowKind::Mutable,
                    },
                );
            }
        }
    }
}
