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

    pub(super) fn stretches(&mut self) {
        let (h, f) = (self.h, self.f);
        let groups = self.view.groups();
        for (id, e) in h.events.iter().enumerate() {
            // The affected subtree and each of its ancestors can
            // change at the *same* dot, even if none of them has a
            // dot of its own. No change reaches a disjoint field.
            let (root, at) = match e.action {
                Enter { slot } | Empty { slot } => (slot, f.bindings[slot].token),
                Write {
                    target, ref input, ..
                } => {
                    if let Input::From(k) = input {
                        self.waiting(target, *k);
                    }
                    (target.slot, target.token)
                }
                WriteField { target, .. } => (target.slot, target.token),
                Read {
                    source,
                    mode: Mode::Move,
                    ..
                } => (source.slot, source.token),
                Build { ref shape, .. } => {
                    if let construction::Mount::Fresh(_, p) = self.builds[&id] {
                        let name = &f.bindings[p.slot].label;
                        for s in groups.family(p.slot) {
                            self.body.columns[s].inside.initial = Some(
                                Word::new(
                                    Fact::Between(s, id),
                                    Claim::Between(name.clone(), Stretch::Building),
                                    p.token,
                                )
                                .also(shape.head),
                            );
                        }
                    }
                    continue;
                }
                _ => continue,
            };
            let b = &f.bindings[root];
            let selection = e.action.field_change().map(|(_, s)| s);
            for s in groups.family(root) {
                use history::Family;
                let member = groups.place(s).field;
                if !b.members.meet(selection.map(|v| v.index), member) {
                    continue;
                }
                let label = self.body.columns[s].label.clone();
                let word = |subject: &str, what| {
                    let w = Word::new(
                        Fact::Between(s, id),
                        Claim::Between(subject.to_owned(), what),
                        b.token,
                    )
                    .also(at);
                    if let Some(field) = selection {
                        w.also(field.token)
                    } else {
                        w
                    }
                };
                // A field is neither a parameter nor a separate
                // declaration. Cite the actual enclosing parameter
                // until entry, and the actual moved place after a take.
                let ty = || groups.first(s).map_or(&b.ty, |(_, v)| &v.ty).clone();
                let mut early = None;
                let current = match e.action {
                    Enter { .. } => {
                        early = Some((
                            b.scope.first,
                            word(&b.label, Stretch::Parameter(b.ty.clone())),
                        ));
                        word(&label, Stretch::Full(ty()))
                    }
                    Empty { .. } => word(&b.label, Stretch::Empty),
                    Write { .. } if b.subject.is_some() => {
                        word("The temporary", Stretch::Full(ty()))
                    }
                    Write { .. } | WriteField { .. } => {
                        let whole = selection.is_none()
                            || member.map_or_else(
                                || h.parts.remaining[&id].len() == b.members.len(),
                                |k| h.parts.remaining[&id].iter().any(|p| p.index == k),
                            );
                        if whole {
                            let end = statement_end(h, at);
                            if end > self.view.mark_row(self.file, id) {
                                let pattern = matches!(e.action,
                                Write { input: Input::From(producer), .. }
                                if h.events[producer].action.receiver() == Some(at));
                                early = Some((
                                    end,
                                    word(&label, Stretch::Receiving { ty: ty(), pattern }),
                                ));
                            }
                            word(&label, Stretch::Full(ty()))
                        } else {
                            word(&label, Stretch::Partial)
                        }
                    }
                    Read { .. } => {
                        if selection.is_some_and(|part| {
                            member != Some(part.index)
                                && b.members.contains_path(member, part.index)
                        }) {
                            word(&label, Stretch::Partial)
                        } else {
                            let call = match self.to[id] {
                                Destination::Argument(k) | Destination::ChosenArgument(k) => {
                                    Some(&self.body.calls[&k])
                                }
                                _ => None,
                            };
                            let fact = Stretch::Moved {
                                moves: self.view.movement(id, e.row),
                                call: call.map(|(n, _)| n.clone()),
                            };
                            let mut w = word(&self.operand_name(id, root), fact);
                            if let Read {
                                source,
                                field: None,
                                ..
                            } = e.action
                            {
                                if source.arrival.is_some() {
                                    w = w.also(source.occurrence());
                                }
                            }
                            if let Some(&(_, site)) = call {
                                w.also(site)
                            } else {
                                w
                            }
                        }
                    }
                    _ => unreachable!(),
                };
                self.body.columns[s].inside.revisions.push(Revision {
                    event: id,
                    word: current,
                    early,
                });
            }
        }

        for (index, end) in h.shared.ends.iter().enumerate() {
            let k = end.issue;
            let Borrow { source, access, .. } = h.events[k].action else {
                unreachable!()
            };
            let subject = h.shared.loans[&k].place();
            let s = groups.column(subject);
            let name = self.operand_name(k, source.slot);
            let access = access.named(subject.field.is_some());
            let (last, until, finish) = match end.requirement() {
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
            let what = if access.kind == BorrowKind::Reserved {
                let Destination::Argument(call) = self.to[k] else {
                    unreachable!()
                };
                Stretch::Reserved {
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
            );
            let word = self.link_field(k, word).also(last);
            let word = finish.into_iter().fold(word, Word::also);
            for col in groups.family(subject.slot) {
                if col != subject.slot || subject.field.is_some() {
                    if !subject.overlaps(groups.place(col), &f.bindings[subject.slot].members) {
                        continue;
                    }
                }
                self.body.columns[col].inside.loans.push(Loan {
                    issue: k,
                    end: match end.last().map(|u| u.by) {
                        Some(Holder::Storage { slot, .. }) => Fact::End(slot),
                        _ => Fact::Release(index),
                    },
                    priority: access.kind != BorrowKind::Shared,
                    word: word.clone(),
                });
            }
        }
        // A reborrow for the caller has no local release. Its
        // effect lasts along the rest of this parameter's line.
        if let Some(issue) = h.shared.returned {
            let Borrow { source, access, .. } = h.events[issue].action else {
                unreachable!()
            };
            let s = source.slot;
            let mutable = access.kind == BorrowKind::Mutable;
            let claim = Claim::Between(f.bindings[s].label.clone(), Stretch::ForCaller { mutable });
            self.body.columns[s].inside.loans.push(Loan {
                issue,
                end: Fact::End(s),
                priority: mutable,
                word: Word::new(Fact::Between(s, issue), claim, source.token),
            });
        }
        for (&id, r) in &h.shared.references {
            if let Some(loss) = self.losses.get(&id) {
                let s = r.slot;
                let b = &f.bindings[s];
                let Some(&at) = self.body.columns[s].invalid.get(&id) else {
                    continue;
                };
                let visits = self.view.conflict_visits(id);
                let sites = loss.links(f);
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
                let mut word = word;
                word.pieces.extend(sites);
                for col in groups.family(s) {
                    self.body.columns[col]
                        .inside
                        .conflicts
                        .insert(id, (at, word.clone()));
                }
            }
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
                for col in groups.family(s) {
                    self.body.columns[col].inside.leaving = Some((end, word.clone()));
                }
            }
        }
    }
}
