//! Re-read one declaration position at a time. Ask which transfers
//! touch it, including operations on the whole. An unmentioned member
//! is present at installation and can owe destruction at the brace.
use super::*;
use history::{Action::*, Cause, Family as _, Mode, Parts, Portion};

/// Depth of the nearest strict prefix with a destructor, including
/// depth zero for a destructor on the binding itself.
pub(in super::super) fn boundary(b: &written::Binding, i: usize) -> Option<usize> {
    for n in (1..b.members[i].path.len()).rev() {
        let p = &b.members[i].path[..n];
        if let Some(j) = b.members.index_of(p) {
            if b.members[j].destructor() {
                return Some(n);
            }
        }
    }
    (behaviour(&b.ty) == Behaviour::Destructor).then_some(0)
}

#[derive(Default)]
pub(super) struct Child {
    changes: Vec<(Id, State)>,
    last: BTreeMap<Id, Id>,
}

impl Child {
    pub fn before(&self, cut: Id) -> Result<State> {
        let n = self.changes.partition_point(|&(k, _)| k < cut);
        self.changes[..n]
            .last()
            .map(|p| p.1)
            .context("no field state at cut")
    }

    pub fn needed(&self, receipt: Id, cut: Id) -> bool {
        self.last.get(&receipt).is_some_and(|&k| k >= cut)
    }
}

impl Basis<'_> {
    pub(super) fn members(&self) -> Result<(Vec<Vec<Child>>, Parts)> {
        let mut proof = Parts::default();
        let mut children = Vec::new();
        for (slot, binding) in self.f.bindings.iter().enumerate() {
            let mut family = vec![];
            let declared = binding.owned();
            for (index, member) in declared.iter().enumerate() {
                let mut child = Child::default();
                let mut state = State::Empty;
                // Independently for this one path, retain the set of
                // strict descendant moves not yet covered by a write.
                // Retiring each child does not retire this receipt.
                let mut holes = BTreeSet::<Vec<usize>>::new();
                let leaf = declared
                    .get(index + 1)
                    .is_none_or(|next| !next.path.starts_with(&member.path));
                // A sum has a separate ordered bill for each
                // private answer. Keep the unrefined state here.
                let glue = (leaf || member.destructor()) && member.drops() && !declared.sum();
                // Only a replacement strictly inside the enclosing
                // destructor can require a separate payment here.
                let parent = boundary(binding, index);
                let uncovered = |depth| parent.is_none_or(|p| p < depth);
                let mut paid = None;
                for (id, event) in self.events.iter().enumerate() {
                    let installed = match state {
                        State::Full(k) | State::Partial(k) => Some(k),
                        _ => None,
                    };
                    let owed = glue && installed.is_some();
                    let mut changed = false;
                    let next = match &event.action {
                        Enter { slot: s } if *s == slot => State::Full(id),
                        Empty { slot: s } if *s == slot => State::Empty,
                        Write { target, .. } if target.slot == slot => {
                            ensure!(
                                paid.take()
                                    == (owed && uncovered(0)).then_some(Cause::Replace(slot)),
                                "field destruction at overwrite"
                            );
                            holes.clear();
                            State::Full(id)
                        }
                        WriteField { target, field, .. } if target.slot == slot => {
                            changed = true;
                            let dest = declared.get(field.index).context("missing destination")?;
                            ensure!(
                                binding.mutable
                                    && dest.visible
                                    && field.path == dest.path
                                    && field.definition == dest.definition,
                                "wrong field destination"
                            );
                            if member.path.starts_with(&dest.path) {
                                ensure!(
                                    paid.take()
                                        == (owed && uncovered(dest.path.len())).then_some(
                                            Cause::Field {
                                                slot,
                                                index: field.index
                                            }
                                        ),
                                    "unpaid or spurious field replacement"
                                );
                                holes.clear();
                                State::Full(id)
                            } else if dest.path.starts_with(&member.path) {
                                let old = installed.context("absent enclosing field")?;
                                child.last.insert(old, id);
                                holes.retain(|p| !p.starts_with(&dest.path));
                                if holes.is_empty() {
                                    State::Full(old)
                                } else {
                                    State::Partial(old)
                                }
                            } else {
                                state
                            }
                        }
                        Read {
                            source,
                            field,
                            receipt,
                            ..
                        }
                        | Borrow {
                            source,
                            field,
                            receipt,
                            ..
                        } if source.slot == slot => {
                            let moves = matches!(
                                event.action,
                                Read {
                                    mode: Mode::Move,
                                    ..
                                }
                            );
                            changed = moves && field.is_some();
                            let mut target = &[][..];
                            if let Some(f) = field {
                                let dest = declared.get(f.index).context("missing operand")?;
                                ensure!(
                                    f.path == dest.path
                                        && f.definition == dest.definition
                                        && dest.visible,
                                    "different or inaccessible field"
                                );
                                if moves && dest.path == member.path {
                                    ensure!(parent.is_none(), "move through a destructor");
                                }
                                if let Read { mode, .. } = &event.action {
                                    ensure!(
                                        matches!(
                                            (mode, dest.moves()),
                                            (Mode::Move, true) | (Mode::Copy | Mode::Update, false)
                                        ),
                                        "wrong field transfer"
                                    );
                                }
                                target = &dest.path;
                            }
                            if member.path.starts_with(target) {
                                let State::Full(k) = state else {
                                    bail!("missing field receipt")
                                };
                                ensure!(
                                    (target != member.path || *receipt == k) && paid.is_none(),
                                    "wrong or already destroyed field"
                                );
                                child.last.insert(k, id);
                                if moves {
                                    holes.clear();
                                    State::Moved(id)
                                } else {
                                    state
                                }
                            } else if target.starts_with(&member.path) {
                                let k = installed.context("missing operand ancestor")?;
                                child.last.insert(k, id);
                                if moves {
                                    holes.insert(target.to_vec());
                                    State::Partial(k)
                                } else {
                                    state
                                }
                            } else {
                                state
                            }
                        }
                        Drop { value, cause } => {
                            let root = match *cause {
                                Cause::Field { slot: s, index: i } if s == slot => {
                                    if index == i {
                                        ensure!(installed == Some(*value), "wrong old field");
                                    }
                                    declared
                                        .get(i)
                                        .context("drop outside declaration")?
                                        .path
                                        .as_slice()
                                }
                                Cause::Replace(s) | Cause::Exit(s) if s == slot => &[][..],
                                _ => continue,
                            };
                            if declared.sum()
                                || root.is_empty()
                                    && behaviour(&binding.ty) == Behaviour::Destructor
                            {
                                continue;
                            }
                            let due = proof.drops.entry(id).or_default();
                            if owed && uncovered(root.len()) && member.path.starts_with(root) {
                                ensure!(paid.replace(*cause).is_none(), "twice destroyed");
                                due.push(Portion {
                                    index,
                                    receipt: installed.context("missing leaf")?,
                                });
                            }
                            continue;
                        }
                        _ => continue,
                    };
                    if changed {
                        let kept = proof.remaining.entry(id).or_default();
                        if let State::Full(receipt) = next {
                            if !declared.sum()
                                || event
                                    .action
                                    .field_change()
                                    .is_some_and(|(_, f)| f.path[0] == member.path[0])
                            {
                                kept.push(Portion { index, receipt });
                            }
                        }
                    }
                    if next != state || child.changes.is_empty() {
                        child.changes.push((id, next));
                    }
                    state = next;
                }
                ensure!(
                    paid == (glue && uncovered(0) && matches!(state, State::Full(_)))
                        .then_some(Cause::Exit(slot)),
                    "field destruction at close"
                );
                proof.exit.entry(slot).or_default().push(state);
                family.push(child);
            }
            if declared.sum() {
                let states = proof.exit.get_mut(&slot).context("missing alternatives")?;
                if let Some(index) = states.iter().position(|s| matches!(s, State::Moved(_))) {
                    if !states.iter().all(|s| matches!(s, State::Moved(_))) {
                        let case = declared[index].path[0];
                        for (m, s) in declared.iter().zip(states.iter_mut()) {
                            if m.path[0] != case {
                                ensure!(matches!(s, State::Full(_)), "two active variants");
                                *s = State::Empty;
                            }
                        }
                    }
                }
            }
            children.push(family);
        }
        ensure!(
            proof.drops.values().all(|due| !due.is_empty()),
            "empty field drop"
        );
        Ok((children, proof))
    }
}
