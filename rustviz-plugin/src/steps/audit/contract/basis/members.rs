//! Re-read one declaration position at a time. Ask which transfers
//! touch it, including operations on the whole. An unmentioned member
//! is present at installation and can owe destruction at the brace.
use super::*;
use history::{Action::*, Cause, Mode, Parts, Portion};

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
            for (index, member) in binding.members.iter().enumerate() {
                let mut child = Child::default();
                let mut state = State::Empty;
                let mut paid = None;
                for (id, event) in self.events.iter().enumerate() {
                    let next = match &event.action {
                        Enter { slot: s } if *s == slot => State::Full(id),
                        Empty { slot: s } if *s == slot => State::Empty,
                        Write { target, .. } if target.slot == slot => {
                            let owes = member.drops() && matches!(state, State::Full(_));
                            ensure!(
                                paid.take() == owes.then_some(Cause::Replace(slot)),
                                "field destruction at overwrite"
                            );
                            State::Full(id)
                        }
                        WriteField { target, field, .. } if target.slot == slot => {
                            let kept = proof.remaining.entry(id).or_default();
                            if field.index != index {
                                if let State::Full(receipt) = state {
                                    kept.push(Portion { index, receipt });
                                }
                                continue;
                            }
                            ensure!(
                                binding.mutable
                                    && member.visible
                                    && member.definition == field.definition,
                                "wrong field destination"
                            );
                            let owes = member.drops() && matches!(state, State::Full(_));
                            ensure!(
                                paid.take() == owes.then_some(Cause::Field { slot, index }),
                                "unpaid or spurious field replacement"
                            );
                            kept.push(Portion { index, receipt: id });
                            State::Full(id)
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
                            let transfer = matches!(
                                event.action,
                                Read {
                                    mode: Mode::Move,
                                    ..
                                }
                            );
                            if let Some(selector) = field {
                                if transfer {
                                    let kept = proof.remaining.entry(id).or_default();
                                    if selector.index != index {
                                        if let State::Full(receipt) = state {
                                            kept.push(Portion { index, receipt });
                                        }
                                    }
                                }
                                if selector.index != index {
                                    continue;
                                }
                                ensure!(
                                    selector.definition == member.definition && member.visible,
                                    "access to a different or inaccessible field"
                                );
                                if let Read { mode, .. } = &event.action {
                                    ensure!(
                                        matches!(
                                            (mode, member.moves()),
                                            (Mode::Move, true) | (Mode::Copy | Mode::Update, false)
                                        ),
                                        "wrong field transfer"
                                    );
                                }
                            }
                            // A whole use demands the current occupant
                            // of *each* field. Its receipt names only the
                            // root and need not be this child's receipt.
                            let State::Full(supplier) = state else {
                                bail!("missing field receipt")
                            };
                            ensure!(
                                (field.is_none() || *receipt == supplier) && paid.is_none(),
                                "wrong or already destroyed field"
                            );
                            child.last.insert(supplier, id);
                            if !transfer {
                                continue;
                            }
                            State::Moved(id)
                        }
                        Drop {
                            value,
                            cause: cause @ Cause::Field { slot: s, index: i },
                        } if *s == slot && *i == index => {
                            ensure!(
                                member.drops()
                                    && state == State::Full(*value)
                                    && paid.replace(*cause).is_none(),
                                "wrong old field"
                            );
                            proof.drops.entry(id).or_default().push(Portion {
                                index,
                                receipt: *value,
                            });
                            continue;
                        }
                        Drop { cause, .. } if matches!(cause,Cause::Replace(s)|Cause::Exit(s) if *s==slot) =>
                        {
                            let due = proof.drops.entry(id).or_default();
                            if let State::Full(receipt) = state {
                                if member.drops() {
                                    ensure!(
                                        paid.replace(*cause).is_none(),
                                        "wrong departing field"
                                    );
                                    due.push(Portion { index, receipt });
                                }
                            }
                            continue;
                        }
                        _ => continue,
                    };
                    child.changes.push((id, next));
                    state = next;
                }
                let owes = member.drops() && matches!(state, State::Full(_));
                ensure!(
                    paid == owes.then_some(Cause::Exit(slot)),
                    "field destruction at close"
                );
                proof.exit.entry(slot).or_default().push(state);
                family.push(child);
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
