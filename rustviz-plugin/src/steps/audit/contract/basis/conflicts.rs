//! A possible future use asks which access would first be crossed.
//! Work backwards, once per operation, without opening or ending
//! any loans. Then propagate the earliest such barrier along edges
//! from supplier to child, including edges through a departed slot.
use super::*;
use chains::Sources;
use history::Action::*;

// Two braces at the same cut occur in source order, before
// the operation at that cut.
type When = (Id, usize);
type Hit = (When, Loss);

#[derive(Clone, Copy, Default)]
struct Next {
    exclusive: Option<Hit>,
    shared: Option<Hit>,
}

impl Next {
    fn read(&mut self, at: Id, why: Loss) {
        self.exclusive = Some(((at, usize::MAX), why));
    }
    fn write(&mut self, at: Id, why: Loss) {
        self.read(at, why);
        self.shared = self.exclusive;
    }
}

impl Basis<'_> {
    pub(super) fn conflicts(&self, s: &mut Sources, closes: &[Close]) -> Result<edits::Barriers> {
        let mut end = vec![None; self.f.bindings.len()];
        for c in closes {
            for &slot in &c.slots {
                ensure!(
                    end[slot].replace((c.cut, c.block.end)).is_none(),
                    "two closing braces"
                );
            }
        }
        ensure!(
            end.iter()
                .zip(&s.changes)
                .enumerate()
                .all(|(slot, (at, v))| {
                    let outer = self.f.bindings[slot].scope == self.f.body.block;
                    let closed = if outer {
                        self.part.to.is_none() && !v.is_empty()
                    } else {
                        v.iter().any(|&(k, _)| k >= self.part.first)
                    };
                    at.is_some() == closed
                }),
            "missing or extra closing brace"
        );
        let mut next = vec![Next::default(); end.len()];
        let mut first = BTreeMap::new();
        for (i, e) in self.events.iter().enumerate().rev() {
            match e.action {
                Borrow { source, access, .. } => {
                    let x = source.slot;
                    let n = &mut next[x];
                    // Query *before* recording this issue as a future
                    // access for earlier issues. A pointer's retirement
                    // alone never prevents a further use of its child.
                    let later = if access.kind == BorrowKind::Mutable {
                        n.exclusive
                    } else {
                        n.shared
                    };
                    let hit = later.or_else(|| {
                        end[x]
                            .filter(|_| !access.through)
                            .map(|at| (at, Loss::Close(x)))
                    });
                    if let Some((time, why)) = hit {
                        first.insert(i, (time, i, why));
                    }
                    match access.kind {
                        BorrowKind::Mutable => n.write(i, Loss::Borrow(i)),
                        BorrowKind::Shared => n.read(i, Loss::SharedBorrow(i)),
                        BorrowKind::Reserved => n.read(i, Loss::Reservation(i)),
                    }
                }
                Read {
                    source,
                    mode: Mode::Move,
                    ..
                } => next[source.slot].write(i, Loss::Move(i)),
                Read {
                    source,
                    mode: Mode::Copy | Mode::Share | Mode::Discriminant,
                    ..
                }
                | Load {
                    source,
                    implicit: false,
                    ..
                } => next[source.slot].read(i, Loss::Read(i)),
                // The implicit read is the first obstacle for an
                // exclusive loan. Its visible cause is the update.
                Read {
                    source,
                    mode: Mode::Update,
                    ..
                }
                | Load {
                    source,
                    implicit: true,
                    ..
                } => next[source.slot].read(i, Loss::Update(i + 2)),
                Write { target, .. } if reference(&self.f.bindings[target.slot].ty) => {
                    // No conflict through this pointer after the
                    // store can concern its previous value.
                    next[target.slot] = Next::default();
                }
                Write { target, .. } | Store { target, .. } | DropThrough { target, .. } => {
                    next[target.slot].write(i, Loss::Replace(i))
                }
                Drop {
                    cause: Cause::Replace(x),
                    ..
                } => next[x].write(i, Loss::Replace(i)),
                Complete { call } => {
                    let Call { ref args, .. } = self.events[call].action else {
                        bail!("missing activation")
                    };
                    for arg in args {
                        if let Input::From(k) = *arg {
                            if let Borrow { source, access, .. } = self.events[k].action {
                                if access.kind == BorrowKind::Reserved {
                                    next[source.slot].write(call, Loss::Activation(call));
                                }
                            }
                        }
                    }
                }
                Enter { .. }
                | Empty { .. }
                | Mention { .. }
                | Save { .. }
                | Inspect { .. }
                | Retire { .. }
                | Iterate { .. }
                | Action::Next { .. }
                | Compute { .. }
                | Call { .. }
                | Build { .. }
                | Unused { .. }
                | Return { .. }
                | Drop {
                    cause: Cause::Exit(_) | Cause::Discard | Cause::Test { .. },
                    ..
                } => {}
            }
        }

        let barriers = first
            .iter()
            .map(|(&i, &(at, _, cause))| (i, (at, cause)))
            .collect();
        // All parents are earlier. The minimum on a path is the
        // earlier of its last link and the entire path to its parent.
        for (&i, loan) in &s.loans {
            if let Some(&earlier) = loan.parent.and_then(|p| first.get(&p)) {
                if first.get(&i).is_none_or(|local| earlier.0 < local.0) {
                    first.insert(i, earlier);
                }
            }
        }
        for (&id, r) in &mut s.references {
            let Origin::Issue(head) = r.origin else {
                continue;
            };
            let changes = &s.changes[r.slot];
            let cutoff = match changes.get(changes.partition_point(|&(at, _)| at <= id)) {
                Some((_, State::Moved(_))) => continue,
                Some(&(at, State::Full(_))) => family::operation(at),
                Some(&(at, State::Empty)) if id < self.part.first => family::operation(at),
                Some((_, State::Empty)) => bail!("second declaration"),
                None => end[r.slot].unwrap_or_else(|| family::operation(self.events.len())),
            };
            if let Some(&(at, issue, why)) = first.get(&head) {
                if at < cutoff {
                    r.lost = Some(why);
                    r.ancestor = (issue != head).then_some(issue);
                }
            }
        }
        Ok(barriers)
    }
}
