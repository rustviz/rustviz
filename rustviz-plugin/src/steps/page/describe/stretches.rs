//! The possible explanations between edits. Index each by what
//! makes it true. The layout knows when that mark has been reached,
//! but neither a brush nor a neighbouring answer supplies a fact.
use super::*;
use crate::steps::words::Stretch;

impl Book<'_> {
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
                Write { target, .. } => {
                    let ty = &f.bindings[target.slot].ty;
                    let last = statement_end(h, target.token);
                    (
                        target.slot,
                        Stretch::Full(ty.clone()),
                        target.token,
                        (last > e.row).then(|| (last, Stretch::Receiving(ty.clone()))),
                    )
                }
                Read {
                    source,
                    mode: Mode::Move,
                    ..
                } => {
                    let call = match self.to[id] {
                        Destination::Argument(k) => Some(self.body.calls[&k].0.clone()),
                        _ => None,
                    };
                    (
                        source.slot,
                        Stretch::Moved { line: e.row, call },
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
            if let (Read { .. }, Destination::Argument(call)) = (&e.action, self.to[id]) {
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
            let name = f.bindings[s].label.clone();
            let use_at = end.last().expect("straight loan");
            let until = end.demand(&h.turns).0;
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
                    until: h.events[until].row,
                }
            };
            let word = Word::new(
                Fact::Between(s, k),
                Claim::Between(name, what),
                source.token,
            )
            .also(last_use(f, h, until));
            self.body.columns[s].inside.loans.push(Loan {
                issue: k,
                end: match use_at.by {
                    Holder::Storage { slot, .. } => Fact::End(slot),
                    _ => Fact::Release(index),
                },
                priority: access.kind != BorrowKind::Shared,
                word,
            });
        }
        for (&id, r) in &h.shared.references {
            if let Some(loss) = self.losses.get(&id) {
                let s = r.slot;
                let b = &f.bindings[s];
                let sites = [
                    f.bindings[loss.source.slot].token,
                    loss.source.token,
                    loss.site,
                ];
                let word = Word::new(
                    Fact::Between(s, id),
                    Claim::Between(
                        b.label.clone(),
                        Stretch::Conflict(loss.cause.clone(), loss.line),
                    ),
                    b.token,
                );
                self.body.columns[s].inside.conflict =
                    Some(sites.into_iter().fold(word, Word::also));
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
                self.body.columns[s].inside.leaving = Some((end, word));
            }
        }
    }
}
