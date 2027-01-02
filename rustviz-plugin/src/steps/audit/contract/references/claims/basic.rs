//! Facts that can be checked at a single transfer or scope end.
//! The sentence and the arrow have separate obligations even if the
//! same name appears in both.
use super::*;
use crate::steps::words::Readers;

impl Application<'_> {
    pub(super) fn readers(&self, issue: Id, readers: &Option<Readers>) -> Result<()> {
        let h = self.h;
        let Some(receipts) = h.shared.at_reservation.get(&issue) else {
            ensure!(readers.is_none(), "unexpected reader at reservation");
            return Ok(());
        };
        let (loans, holders, lifetime, targets) = match readers {
            Some(Readers::Present {
                loans,
                holders,
                lifetime,
            }) => (loans, holders, lifetime, None),
            Some(Readers::Places {
                loans,
                holders,
                lifetime,
                targets,
            }) => (loans, holders, lifetime, Some(targets)),
            _ => bail!("missing readers at reservation"),
        };
        if let Some(named) = targets {
            ensure!(named.len() == receipts.len(), "missing readers' places");
        }
        let mut named = BTreeSet::new();
        let mut names = vec![];
        let mut linked = false;
        for (index, d) in receipts.iter().enumerate() {
            let slot = match d.by {
                Holder::Named { slot, .. } => slot,
                Holder::Lifetime {
                    slot,
                    argument: None,
                    ..
                } => {
                    linked = true;
                    slot
                }
                _ => bail!("unexpected reader at reservation"),
            };
            if let Some(places) = targets {
                ensure!(
                    places[index].place == h.borrowed_label(self.f, d.issue)?,
                    "wrong reader's place"
                );
            }
            if named.insert(slot) || targets.is_some() {
                names.push(&self.f.bindings[slot].label);
            }
        }
        // Count earlier intervals covering the reservation, once per
        // distinct issue, even when the pointer has been copied.
        let wanted = h.shared.loans[&issue].place();
        let count = self
            .finish
            .range(..issue)
            .filter(|(k, t)| {
                h.shared.loans[k]
                    .place()
                    .overlaps(wanted, &self.f.bindings[wanted.slot].members)
                    && **t > (issue, usize::MAX)
            })
            .count();
        ensure!(
            count > 0 && *loans == count && *lifetime == linked && holders.iter().eq(names),
            "wrong readers at reservation"
        );
        Ok(())
    }

    pub(super) fn basic(&self, word: &Sentence) -> Result<()> {
        let h = self.h;
        match (word.fact, &word.claim) {
            (
                Fact::Event(k),
                Claim::Borrow {
                    slice,
                    access,
                    weakened,
                    name,
                    owner,
                },
            ) => {
                let (source, kind, field) = match &h.events[k].action {
                    Action::Borrow {
                        source,
                        access,
                        field,
                        ..
                    } => (source, *access, field),
                    Action::Read {
                        source,
                        mode: Mode::Share,
                        field: f @ Some(_),
                        ..
                    } => (source, history::Access::SHARED, f),
                    _ => bail!("no named borrow"),
                };
                let arrow = self.transfers.get(&k).context("missing borrow arrow")?;
                let Subject::Slot(slot) = arrow.to else {
                    bail!("no named recipient")
                };
                ensure!(
                    *access == kind.named(field.is_some())
                        && *slice == h.shared.slices.contains(&k)
                        && *weakened == h.shared.weakens(k)
                        && *name == self.columns[slot].label
                        && *owner
                            == crate::steps::audit::selected_name(
                                &self.columns[source.slot].label,
                                field.as_ref()
                            ),
                    "wrong named borrow"
                );
            }
            (Fact::Event(k), Claim::FieldBorrow { place, as_slice }) => {
                let Action::Read {
                    source,
                    mode: Mode::Share,
                    field: Some(field),
                    ..
                } = &h.events[k].action
                else {
                    bail!("no field return")
                };
                ensure!(
                    *place
                        == crate::steps::audit::part(
                            &self.f.bindings[source.slot].label,
                            &field.spelling
                        )
                        && *as_slice == h.shared.slices.contains(&k),
                    "wrong field return"
                );
            }
            (
                Fact::Event(k),
                Claim::Copy(x, _) | Claim::Move(x, _) | Claim::UnusedCopy(x) | Claim::UnusedMove(x),
            ) => {
                let Action::Read {
                    source,
                    mode,
                    field,
                    ..
                } = &h.events[k].action
                else {
                    bail!("missing source of copy or move")
                };
                let moves = matches!(word.claim, Claim::Move(..) | Claim::UnusedMove(_));
                ensure!(
                    matches!(mode, Mode::Copy | Mode::Share | Mode::Move)
                        && moves == (*mode == Mode::Move)
                        && *x
                            == crate::steps::audit::selected_name(
                                &self.columns[source.slot].label,
                                field.as_ref()
                            ),
                    "wrong copy or move"
                );
            }
            (Fact::Event(k), Claim::Replaced(x, ty)) => match h.events[k].action {
                Action::Drop {
                    cause: Cause::Replace(s),
                    ..
                } => ensure!(
                    *x == self.f.bindings[s].label && *ty == self.f.bindings[s].ty,
                    "wrong replaced binding"
                ),
                Action::Drop {
                    cause: Cause::Field { slot, index },
                    ..
                } => {
                    let Action::WriteField { target, field, .. } = &h.events[k + 1].action else {
                        bail!("missing replacement of field")
                    };
                    ensure!(
                        target.slot == slot
                            && field.index == index
                            && *ty == field.ty
                            && *x
                                == crate::steps::audit::selected_name(
                                    &self.f.bindings[slot].label,
                                    Some(field)
                                ),
                        "wrong replaced field"
                    );
                }
                _ => bail!("missing drop on replacement"),
            },
            (Fact::Scope(s), Claim::Scope(x, line)) => {
                let b = &self.f.bindings[s];
                ensure!(
                    *x == b.label && *line == b.declared.last,
                    "wrong declaration end"
                );
            }
            (Fact::End(s), Claim::Leaves(x, ty, why)) => {
                let b = &self.f.bindings[s];
                let valid = match (why, h.exit[s], h.destruction[s]) {
                    (Exit::Moved(row), State::Moved(k), None) => *row == h.events[k].row,
                    (Exit::Plain, State::Empty | State::Full(_), None) => true,
                    (Exit::Parts { .. }, State::Partial(r), due) => {
                        let mut paid = None;
                        if let Some(k) = due {
                            let Action::Drop {
                                value,
                                cause: Cause::Exit(slot),
                            } = h.events[k].action
                            else {
                                bail!("wrong partial drop")
                            };
                            ensure!(s == slot, "wrong partial owner");
                            paid = Some((k, value));
                        }
                        *why == Contract::partial_exit(self.f, h, s, r, paid)?.0
                    }
                    (Exit::Dropped, State::Full(_), Some(k)) => {
                        matches!(h.events[k].action,Action::Drop {cause:Cause::Exit(slot), ..} if slot==s)
                    }
                    _ => false,
                };
                ensure!(
                    valid && x == crate::steps::audit::departing(b) && *ty == b.ty,
                    "wrong departure at scope end"
                );
            }
            _ => {}
        }
        Ok(())
    }
}
