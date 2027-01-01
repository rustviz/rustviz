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

#[derive(Default)]
struct Next {
    exclusive: Option<Hit>,
    shared: Option<Hit>,
    // A shared issue on a field sees only its own or a root write.
    children: Vec<Option<Hit>>,
}

impl Next {
    fn read(&mut self, at: Id, why: Loss) {
        self.exclusive = Some(((at, usize::MAX), why));
    }
    fn write(&mut self, at: Id, why: Loss) {
        self.read(at, why);
        self.shared = self.exclusive;
        self.children.fill(self.shared);
    }
    fn change(&mut self, at: Id, field: Option<usize>, why: Loss) -> Result<()> {
        if let Some(index) = field {
            self.read(at, why);
            self.shared = self.exclusive;
            *self
                .children
                .get_mut(index)
                .context("change to absent child")? = self.shared;
        } else {
            self.write(at, why);
        }
        Ok(())
    }
}

impl Basis<'_> {
    pub(super) fn conflicts(&self, s: &mut Sources, closes: &[Close]) -> Result<()> {
        let mut end = vec![None; self.f.bindings.len()];
        for c in closes {
            for &slot in &c.slots {
                ensure!(
                    end[slot].replace((c.cut, c.block.end)).is_none(),
                    "two closing braces"
                );
            }
        }
        let end = end
            .into_iter()
            .collect::<Option<Vec<_>>>()
            .context("missing closing brace")?;
        let mut next: Vec<_> = self
            .f
            .bindings
            .iter()
            .map(|b| Next {
                children: vec![None; b.members.len()],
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
                    let n = &mut next[x];
                    // Query *before* recording this issue as a future
                    // access for earlier issues. A pointer's retirement
                    // alone never prevents a further use of its child.
                    let later = if access.kind == BorrowKind::Mutable {
                        n.exclusive
                    } else if let Some(f) = field {
                        // A packed member can occur only as a print
                        // operand with no saved reference.
                        n.children.get(f.index).copied().unwrap_or(n.shared)
                    } else {
                        n.shared
                    };
                    let hit =
                        later.or_else(|| (!access.through).then_some((end[x], Loss::Close(x))));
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
                    ref field,
                    ..
                } => next[source.slot].change(i, field.as_ref().map(|s| s.index), Loss::Move(i))?,
                WriteField {
                    target, ref field, ..
                } => next[target.slot].change(i, Some(field.index), Loss::Replace(i))?,
                Drop {
                    cause: Cause::Field { slot, index },
                    ..
                } => next[slot].change(i, Some(index), Loss::Replace(i))?,
                Read {
                    source,
                    mode: Mode::Copy | Mode::Share,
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
                                    next[source.slot].write(i, Loss::Activation(call));
                                }
                            }
                        }
                    }
                }
                Enter { .. }
                | Empty { .. }
                | Inspect { .. }
                | Retire { .. }
                | Compute { .. }
                | Call { .. }
                | Build { .. }
                | Unused { .. }
                | Return { .. }
                | Drop {
                    cause: Cause::Exit(_) | Cause::Discard,
                    ..
                } => {}
            }
        }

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
            if s.exit[r.slot] != State::Full(id) {
                continue;
            }
            if let Some(&(at, issue, why)) = first.get(&head) {
                if at < end[r.slot] {
                    r.lost = Some(why);
                    r.ancestor = (issue != head).then_some(issue);
                }
            }
        }
        Ok(())
    }
}
