//! A possible future use asks which access would first be crossed.
//! Work backwards, once per operation, without opening or ending
//! any loans. Keep the obstruction on *each* issue separately,
//! then compare all the issues needed by a surviving reference.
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
    pub(super) fn conflicts(
        &self,
        s: &mut Sources,
        closes: &[Close],
        earlier: &[history::StorageEnd],
    ) -> Result<edits::Barriers> {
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
                    if x >= next.len() {
                        continue;
                    } // statement temporary
                    let n = &mut next[x];
                    // Query *before* recording this issue as a future
                    // access for earlier issues. A pointer's retirement
                    // alone never prevents a further use of its child.
                    let later = if access.kind == BorrowKind::Mutable {
                        n.exclusive
                    } else {
                        n.shared
                    };
                    let close = earlier
                        .iter()
                        .find(|c| c.slot == x && c.cut > i)
                        .map(|c| (c.cut, self.f.bindings[x].scope.end))
                        .or(end[x]);
                    // A later write can be the next declaration of
                    // the very same local. The old storage ends first.
                    let hit = later
                        .into_iter()
                        .chain(
                            close
                                .filter(|_| !access.through)
                                .map(|at| (at, Loss::Close(x))),
                        )
                        .min_by_key(|&(time, _)| time);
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
                    mode: Mode::Copy | Mode::Share | Mode::Discriminant | Mode::Field(_),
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
                        if let Input::From(k) = *arg.address(self.events) {
                            if let Borrow { source, access, .. } = self.events[k].action {
                                if access.kind == BorrowKind::Reserved {
                                    next[source.slot].write(call, Loss::Activation(call));
                                }
                            }
                        }
                    }
                }
                // Accesses on the next instance of this local
                // cannot invalidate borrows from this instance.
                Empty { slot } => next[slot] = Next::default(),
                Enter { .. }
                | Mention { .. }
                | Save { .. }
                | Inspect { .. }
                | Retire { .. }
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
            .filter(|(_, (at, _, _))| at.0 >= self.part.first)
            .map(|(&i, &(at, _, cause))| (i, (at, cause)))
            .collect();
        for (&id, r) in &mut s.references {
            let changes = &s.changes[r.slot];
            let cutoff = match changes.get(changes.partition_point(|&(at, _)| at <= id)) {
                Some((_, State::Moved(_))) => continue,
                Some(&(at, State::Full(_))) => family::operation(at),
                Some(&(at, State::Empty)) if id < self.part.first => family::operation(at),
                Some((_, State::Empty)) => bail!("second declaration"),
                None => end[r.slot].unwrap_or_else(|| family::operation(self.events.len())),
            };
            let needed: &[Id] = match &r.origin {
                Origin::Issue(k) => std::slice::from_ref(k),
                Origin::Result(call) => &s.results[call],
                Origin::Parameter(_) | Origin::Literal => continue,
            };
            let mut losses = BTreeMap::new();
            let mut earliest = None;
            for &head in needed {
                for &k in s.paths[&head].iter().rev() {
                    let Some(&(at, issue, why)) = first.get(&k) else {
                        continue;
                    };
                    if at >= cutoff {
                        continue;
                    }
                    losses.insert(issue, why);
                    // The close of inner storage precedes the outer
                    // brace. At one brace, drop in reverse slot order.
                    let order = (at, std::cmp::Reverse(s.loans[&issue].owner));
                    if earliest.is_none_or(|(prior, _, _)| order < prior) {
                        earliest = Some((order, issue, why));
                    }
                }
            }
            r.conflicts = losses.into_iter().collect();
            if let Some((_, issue, why)) = earliest {
                r.lost = Some(why);
                r.ancestor = matches!(r.origin,Origin::Issue(k) if k!=issue).then_some(issue);
            }
        }
        Ok(barriers)
    }
}
