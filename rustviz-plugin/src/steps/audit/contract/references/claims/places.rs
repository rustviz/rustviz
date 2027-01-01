//! A lifetime bound can require that an input stay borrowed without
//! identifying the value reached by a returned pointer. Trace actual
//! pointer assignments backwards, independently of the loan family.
use super::*;
use crate::steps::words::{Delivery, Supply};

impl Application<'_> {
    fn local_owner(&self, mut id: Id) -> Result<Option<Slot>> {
        loop {
            let next = match self.h.events[id].action {
                Action::Write {
                    input: Input::From(k),
                    ..
                }
                | Action::Save {
                    input: Input::From(k),
                    ..
                } => k,
                Action::Read { receipt, .. } => receipt,
                Action::Borrow {
                    source,
                    access,
                    receipt,
                } => {
                    if !access.through {
                        return Ok(Some(source.slot));
                    }
                    receipt
                }
                // Neither a parameter nor a call identifies a local.
                Action::Enter { .. } | Action::Call { .. } => return Ok(None),
                _ => bail!("no source for this pointer"),
            };
            ensure!(next < id, "pointer source after use");
            id = next;
        }
    }

    fn place(&self, id: Id, p: &Pointee) -> Result<()> {
        let h = self.h;
        let (source, receipt) = match h.events[id].action {
            Action::Load {
                source, receipt, ..
            }
            | Action::Store {
                target: source,
                receipt,
                ..
            }
            | Action::DropThrough {
                target: source,
                receipt,
            } => (source, receipt),
            _ => bail!("no pointer at this event"),
        };
        let owner = self.local_owner(receipt)?;
        let local = owner.map(|slot| &self.f.bindings[slot]);
        ensure!(
            p.pointer == self.f.bindings[source.slot].label
                && p.owner.as_ref() == local.map(|b| &b.label),
            "wrong name or owner behind pointer"
        );
        let (object, link) = h.indirect.get(&id).context("missing pointer access")?;
        ensure!(
            object == p && *link == local.map(|b| b.token),
            "wrong object or link behind pointer"
        );
        Ok(())
    }

    pub(super) fn indirect(&self, word: &Sentence) -> Result<()> {
        let Fact::Event(k) = word.fact else {
            return Ok(());
        };
        match &word.claim {
            Claim::IndirectCopy(p, _)
            | Claim::Contribute {
                from: Supply::Through(p),
                ..
            } => {
                ensure!(
                    matches!(self.h.events[k].action, Action::Load { .. }),
                    "missing load"
                );
                self.place(k, p)?;
            }
            Claim::Finish {
                to: Delivery::Through(p),
                ..
            } => {
                self.place(
                    *self
                        .stores
                        .get(&k)
                        .context("missing delivery through pointer")?,
                    p,
                )?;
            }
            Claim::IndirectWrite(p, ty, from) => {
                // A transfer is attached to its producer. A constant,
                // calculation or previously saved copy has a store dot.
                let write = self.stores.get(&k).copied().unwrap_or(k);
                let Action::Store {
                    target, ref input, ..
                } = self.h.events[write].action
                else {
                    bail!("missing write through pointer")
                };
                self.place(write, p)?;
                ensure!(
                    matches!((&self.f.bindings[target.slot].ty, ty),
                    (Kind::Mutable(inner), Kind::Value(t)) if t==inner),
                    "wrong type stored through pointer"
                );
                let valid = match (input, from) {
                    (Input::Constant, WriteFrom::Literal)
                    | (Input::Computed(_), WriteFrom::Calculation) => true,
                    (Input::From(i), how) => match (&self.h.events[*i].action, how) {
                        (Action::Load { .. }, WriteFrom::Through(q)) if k == *i => {
                            self.place(k, q)?;
                            true
                        }
                        (Action::Load { source, .. }, WriteFrom::Saved(name)) if k == write => {
                            *name == self.f.bindings[source.slot].label
                        }
                        (Action::Read { source, .. }, WriteFrom::Binding(name)) if k == *i => {
                            *name == self.f.bindings[source.slot].label
                        }
                        (Action::Call { path, .. }, WriteFrom::Call(name)) if k == *i => {
                            *name == self.name(*path)?
                        }
                        _ => false,
                    },
                    _ => false,
                };
                ensure!(valid, "wrong source for write through pointer");
            }
            _ => {}
        }
        Ok(())
    }
}
