//! The possible explanations between edits. Index each by what
//! makes it true. The layout knows when that mark has been reached,
//! but neither a brush nor a neighbouring answer supplies a fact.
use super::*;
use crate::steps::words::{Conflicts, Relative, Stretch};

impl Book<'_> {
    fn waiting(&mut self, target: Place, k: Id) {
        let Save { choice, input, .. } = &self.h.events[k].action else {
            return;
        };
        let f = self.f;
        let r = self.view.names().places[&choice.bounds()];
        if r.slot == target.slot {
            // A result in the empty destination's column.
            // Input transfers and literal supplies are dated
            // by their own dots, before the common assignment.
            let event = match input {
                Input::From(i) => *i,
                _ => k,
            };
            let name = f.bindings[r.slot].label.clone();
            let saved = Stretch::Waiting {
                name: name.clone(),
                keyword: r.keyword,
            };
            self.body.columns[r.slot].inside.revisions.push(Revision {
                event,
                word: Word::new(
                    Fact::Between(r.slot, event),
                    Claim::Between(name, saved),
                    target.token,
                )
                .also(r.token),
                early: None,
            });
        }
    }

    fn reservation(&self, k: Id, owner: &str) -> Option<(Fact, Word)> {
        let h = self.h;
        h.activation(k)?;
        let Borrow { source, access, .. } = h.events[k].action else {
            unreachable!()
        };
        let (call, path) = &self.body.calls[&h.shared.arguments[&k].call];
        let before = Stretch::Reserved {
            through: access.through,
            call: call.clone(),
            continues: true,
        };
        let word = Word::new(
            Fact::Between(source.slot, k),
            Claim::Between(owner.to_owned(), before),
            source.token,
        )
        .also(*path);
        Some((Fact::At(path.start, path.end, history::Op::Complete), word))
    }
    pub(super) fn stretches(&mut self) {
        let (h, f) = (self.h, self.f);
        for (id, e) in h.events.iter().enumerate() {
            let (s, what, token, early) = match e.action {
                Enter { slot } => {
                    let b = &f.bindings[slot];
                    (
                        slot,
                        Stretch::Full(b.ty.clone()),
                        b.token,
                        Some((b.scope.first, Stretch::Parameter(b.ty.clone()))),
                    )
                }
                Empty { slot } => (slot, Stretch::Empty, f.bindings[slot].token, None),
                Write {
                    target, ref input, ..
                } => {
                    if let Input::From(k) = input {
                        self.waiting(target, *k);
                    }
                    let ty = &f.bindings[target.slot].ty;
                    let last = statement_end(h, target.token);
                    (
                        target.slot,
                        Stretch::Full(ty.clone()),
                        target.token,
                        (last > self.view.mark_row(self.file, id))
                            .then(|| (last, Stretch::Receiving(ty.clone()))),
                    )
                }
                Read {
                    source,
                    mode: Mode::Move,
                    ..
                } => {
                    let call = match self.to[id] {
                        Destination::Argument(k) | Destination::ChosenArgument(k) => {
                            Some(self.body.calls[&k].0.clone())
                        }
                        _ => None,
                    };
                    (
                        source.slot,
                        Stretch::Moved {
                            moves: self.view.movement(id, source.token.first),
                            call,
                        },
                        source.token,
                        None,
                    )
                }
                Build { ref shape, .. } => {
                    if let construction::Mount::Fresh(_, p) = self.builds[&id] {
                        let name = f.bindings[p.slot].label.clone();
                        self.body.columns[p.slot].inside.initial = Some(
                            Word::new(
                                Fact::Between(p.slot, id),
                                Claim::Between(name, Stretch::Building),
                                p.token,
                            )
                            .also(shape.head),
                        );
                    }
                    continue;
                }
                _ => continue,
            };
            let b = &f.bindings[s];
            let word = |what| {
                Word::new(
                    Fact::Between(s, id),
                    Claim::Between(b.label.clone(), what),
                    b.token,
                )
                .also(token)
            };
            let mut current = word(what);
            if let (Read { .. }, Destination::Argument(call) | Destination::ChosenArgument(call)) =
                (&e.action, self.to[id])
            {
                current = current.also(self.body.calls[&call].1);
            }
            self.body.columns[s].inside.revisions.push(Revision {
                event: id,
                word: current,
                early: early.map(|(row, claim)| (row, word(claim))),
            });
        }
        for (index, end) in h.shared.ends.iter().enumerate() {
            let k = end.issue;
            let Borrow { source, access, .. } = h.events[k].action else {
                unreachable!()
            };
            let s = source.slot;
            let name = self.body.columns[s].label.clone();
            let (last, until, finish) = match end.requirement() {
                history::Requirement::Caller => continue,
                history::Requirement::Use(id) => {
                    let last = demand(f, h, id);
                    (last.site, last.end, last.finish(self.file))
                }
                history::Requirement::Entrance { turn } => {
                    let t = &h.turns[turn];
                    let at = branch::entrance(self.file, &t.fork, t.arm).1;
                    (at, at.first, None)
                }
            };
            let access = h.shared.at_cut(access, k, end.at(&h.turns).0);
            let what = if access.kind == BorrowKind::Reserved {
                let Destination::Argument(call) = self.to[k] else {
                    unreachable!()
                };
                Stretch::Reserved {
                    continues: false,
                    through: access.through,
                    call: self.body.calls[&call].0.clone(),
                }
            } else {
                Stretch::Borrow {
                    access,
                    until: vec![until],
                }
            };
            let word = Word::new(
                Fact::Between(s, k),
                Claim::Between(name, what),
                source.token,
            )
            .also(last);
            let word = finish.into_iter().fold(word, Word::also);
            let reserved = self.reservation(k, &self.body.columns[s].label);
            self.body.columns[s].inside.loans.push(Loan {
                reserved,
                issue: k,
                end: match end.last().map(|u| u.by) {
                    Some(Holder::Storage { slot, .. }) => Fact::End(slot),
                    _ => Fact::Release(index),
                },
                priority: access.kind != BorrowKind::Shared,
                word,
            });
        }
        // A reborrow for the caller has no local release. Its
        // effect lasts along the rest of this parameter's line.
        for &issue in &h.shared.returned {
            let Borrow { source, access, .. } = h.events[issue].action else {
                unreachable!()
            };
            let s = source.slot;
            let mutable = access.kind != BorrowKind::Shared;
            let claim = Claim::Between(f.bindings[s].label.clone(), Stretch::ForCaller { mutable });
            let reserved = self.reservation(issue, &self.body.columns[s].label);
            self.body.columns[s].inside.loans.push(Loan {
                reserved,
                issue,
                end: match h.shared.ends.iter().position(|e| {
                    e.issue == issue
                        && matches!(e.last().map(|u| u.by), Some(Holder::Replaced { .. }))
                }) {
                    Some(index) => Fact::Release(index),
                    None => Fact::End(s),
                },
                priority: mutable,
                word: Word::new(Fact::Between(s, issue), claim, source.token),
            });
        }
        for (&id, loss) in &self.losses {
            let s = h.shared.holder_slot(id);
            let b = &f.bindings[s];
            let col = &mut self.body.columns[s];
            let Some(&at) = col.invalid.get(&id) else {
                continue;
            };
            let visits = self.view.conflict_visits(id);
            let sites = [
                f.bindings[loss.source.slot].token,
                loss.source.token,
                loss.site,
            ];
            let word = Word::new(
                Fact::Between(s, id),
                Claim::Between(
                    b.label.clone(),
                    Stretch::Conflict(Conflicts {
                        arrivals: visits,
                        acts: vec![loss.act(f, visits, Relative::Before)],
                    }),
                ),
                b.token,
            );
            col.inside
                .conflicts
                .insert(id, (at, sites.into_iter().fold(word, Word::also)));
        }
        if let Some(end) = f.body.return_end() {
            for (s, b) in f
                .bindings
                .iter()
                .enumerate()
                .filter(|(_, b)| b.scope == f.body.block)
            {
                let word = Word::new(
                    Fact::Departure(s),
                    Claim::Between(b.label.clone(), Stretch::Returning),
                    b.token,
                )
                .also(last_byte(b.scope));
                self.body.columns[s].inside.leaving = Some((end, word));
            }
        }
    }
}
