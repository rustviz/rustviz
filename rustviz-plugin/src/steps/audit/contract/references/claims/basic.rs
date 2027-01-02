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
        let Some(Readers::Present {
            loans,
            holders,
            lifetime,
            carried,
        }) = readers
        else {
            bail!("missing readers at reservation")
        };
        let mut named = BTreeSet::new();
        let mut names = vec![];
        let mut linked = false;
        for d in receipts {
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
            if named.insert(slot) {
                names.push(&self.f.bindings[slot].label);
            }
        }
        // Count earlier intervals covering the reservation, once per
        // distinct issue, even when the pointer has been copied.
        let owner = h.shared.loans[&issue].owner;
        let count = self
            .finish
            .range(..issue)
            .filter(|(k, t)| h.shared.loans[k].owner == owner && **t > (issue, usize::MAX))
            .count();
        ensure!(
            *carried
                == receipts.iter().any(|d| h
                    .shared
                    .enclosed
                    .values()
                    .any(|p| p.by == d.by && p.issues.contains(&d.issue)))
                && count > 0
                && *loans == count
                && *lifetime == linked
                && holders.iter().eq(names),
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
                    through_return,
                    slice,
                    access,
                    weakened,
                    name,
                    owner,
                },
            ) => {
                let Action::Borrow {
                    source,
                    access: kind,
                    ..
                } = h.events[k].action
                else {
                    bail!("no named borrow")
                };
                let arrow = self.transfers.get(&k).context("missing borrow arrow")?;
                let Subject::Slot(slot) = arrow.to else {
                    bail!("no named recipient")
                };
                ensure!(
                    *access == kind
                        && *through_return == h.shared.returned.contains(&k)
                        && *slice == h.shared.slices.contains(&k)
                        && *weakened == h.shared.weakens(k)
                        && *name == self.columns[slot].label
                        && *owner == self.columns[source.slot].label,
                    "wrong named borrow"
                );
            }
            (Fact::Event(k), Claim::FieldBorrow { place, as_slice }) => {
                let Action::Read {
                    source,
                    mode: Mode::Field(field),
                    ..
                } = &h.events[k].action
                else {
                    bail!("no field return")
                };
                ensure!(
                    *place == format!("{}.{}", self.f.bindings[source.slot].label, field.name)
                        && *as_slice == h.shared.slices.contains(&k),
                    "wrong field return"
                );
            }
            (
                Fact::Event(k),
                Claim::Copy(x, _) | Claim::Move(x, _) | Claim::UnusedCopy(x) | Claim::UnusedMove(x),
            ) => {
                let Action::Read { source, mode, .. } = &h.events[k].action else {
                    bail!("missing source of copy or move")
                };
                let moves = matches!(word.claim, Claim::Move(..) | Claim::UnusedMove(_));
                ensure!(
                    matches!(mode, Mode::Copy | Mode::Share | Mode::Move)
                        && moves == (*mode == Mode::Move)
                        && *x == self.columns[source.slot].label,
                    "wrong copy or move"
                );
            }
            (Fact::Event(k), Claim::Replaced(x, ty)) => {
                let Action::Drop {
                    cause: Cause::Replace(s),
                    ..
                } = h.events[k].action
                else {
                    bail!("missing drop on replacement")
                };
                ensure!(
                    *x == self.f.bindings[s].label && *ty == self.f.bindings[s].ty,
                    "wrong replaced binding"
                );
            }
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
                    (Exit::Dropped, State::Full(_), Some(k)) => {
                        matches!(h.events[k].action,Action::Drop {cause:Cause::Exit(slot), ..} if slot==s)
                    }
                    _ => false,
                };
                ensure!(
                    valid && *x == b.label && *ty == b.ty,
                    "wrong departure at scope end"
                );
            }
            _ => {}
        }
        Ok(())
    }
}
