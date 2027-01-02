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

// For an issue on p, find the next operation on p or on
// *any* child. For one on p.f, find the next on p or p.f.
// The two queries differ for each kind of obstruction.
#[derive(Clone, Copy, Default)]
struct Hits {
    exclusive: Option<Hit>,
    shared: Option<Hit>,
}

#[derive(Default)]
struct Next<'a> {
    members: &'a [history::Member],
    whole: Hits,
    children: Vec<Hits>,
}

impl Next<'_> {
    fn record(&mut self, at: Id, child: Option<usize>, why: Loss, write: bool) -> Result<()> {
        let update = |hits: &mut Hits| {
            hits.exclusive = Some(((at, usize::MAX), why));
            if write {
                hits.shared = hits.exclusive;
            }
        };
        update(&mut self.whole);
        match child {
            Some(i) => {
                let path = &self.members.get(i).context("absent child")?.path;
                for (m, hits) in self.members.iter().zip(&mut self.children) {
                    if path.iter().zip(&m.path).all(|(a, b)| a == b) {
                        update(hits);
                    }
                }
            }
            None => self.children.iter_mut().for_each(update),
        }
        Ok(())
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
                .all(|(at, v)| at.is_none() == v.is_empty()),
            "missing or extra closing brace"
        );
        let mut next: Vec<_> = self
            .f
            .bindings
            .iter()
            .map(|b| Next {
                members: &b.members,
                children: vec![Hits::default(); b.members.len()],
                ..Next::default()
            })
            .collect();
        let mut first = BTreeMap::new();
        for (i, e) in self.events.iter().enumerate().rev() {
            match e.action {
                Borrow {
                    source,
                    access,
                    ref field,
                    ..
                } => {
                    let x = source.slot;
                    if x >= next.len() {
                        continue;
                    } // statement temporary
                    let n = &mut next[x];
                    // Query *before* recording this issue as a future
                    // access for earlier issues. A pointer's retirement
                    // alone never prevents a further use of its child.
                    let index = field.as_ref().map(|f| f.index);
                    let child = if n.children.is_empty() && index.is_some() {
                        // Packed printing installs no named reference.
                        ensure!(access.direct_shared(), "packed field access");
                        None
                    } else {
                        index
                    };
                    let hits = match child {
                        Some(j) => n.children.get(j).context("absent borrowed field")?,
                        None => &n.whole,
                    };
                    let later = if access.kind == BorrowKind::Mutable {
                        hits.exclusive
                    } else {
                        hits.shared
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
                        BorrowKind::Mutable => n.record(i, child, Loss::Borrow(i), true)?,
                        BorrowKind::Shared => n.record(i, child, Loss::SharedBorrow(i), false)?,
                        BorrowKind::Reserved => n.record(i, child, Loss::Reservation(i), false)?,
                    }
                }
                Read {
                    source,
                    ref mode,
                    ref field,
                    ..
                } => {
                    let cause = match mode {
                        Mode::Move => Loss::Move(i),
                        Mode::Copy | Mode::Share | Mode::Discriminant => Loss::Read(i),
                        // The implicit read first obstructs an exclusive
                        // loan. The student sees the dot of the store.
                        Mode::Update => Loss::Update(i + 2),
                    };
                    next[source.slot].record(
                        i,
                        field.as_ref().map(|f| f.index),
                        cause,
                        *mode == Mode::Move,
                    )?;
                }
                WriteField {
                    target, ref field, ..
                } => {
                    next[target.slot].record(i, Some(field.index), Loss::Replace(i), true)?;
                }
                Drop {
                    cause: Cause::Field { slot, index },
                    ..
                } => {
                    next[slot].record(i, Some(index), Loss::Replace(i), true)?;
                }
                Load {
                    source,
                    implicit,
                    ref field,
                    ..
                } => {
                    let cause = if implicit {
                        Loss::Update(i + 2)
                    } else {
                        Loss::Read(i)
                    };
                    next[source.slot].record(i, field.as_ref().map(|f| f.index), cause, false)?;
                }
                Store {
                    target, ref field, ..
                }
                | DropThrough {
                    target, ref field, ..
                } => {
                    next[target.slot].record(
                        i,
                        field.as_ref().map(|f| f.index),
                        Loss::Replace(i),
                        true,
                    )?;
                }
                Write { target, .. } if reference(&self.f.bindings[target.slot].ty) => {
                    // A new receipt cannot block a child of the old pointer.
                    let n = &mut next[target.slot];
                    n.whole = Hits::default();
                    n.children.fill(Hits::default());
                }
                Write { target, .. } => {
                    next[target.slot].record(i, None, Loss::Replace(i), true)?;
                }
                Drop {
                    cause: Cause::Replace(x),
                    ..
                } => next[x].record(i, None, Loss::Replace(i), true)?,
                Complete { call } => {
                    let Call { ref args, .. } = self.events[call].action else {
                        bail!("missing activation")
                    };
                    for arg in args {
                        if let Input::From(k) = *arg.address(self.events) {
                            if let Borrow {
                                source,
                                access,
                                ref field,
                                ..
                            } = self.events[k].action
                            {
                                if access.kind == BorrowKind::Reserved {
                                    next[source.slot].record(
                                        call,
                                        field.as_ref().map(|f| f.index),
                                        Loss::Activation(call),
                                        true,
                                    )?;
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
        for (&id, r) in &mut s.references {
            let changes = &s.changes[r.slot];
            let cutoff = match changes.get(changes.partition_point(|&(at, _)| at <= id)) {
                Some((_, State::Moved(_))) => continue,
                Some(&(at, State::Full(_))) => family::operation(at),
                Some((_, State::Empty | State::Partial(_))) => {
                    bail!("second declaration or partial pointer")
                }
                None => end[r.slot].context("no close for reference")?,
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
