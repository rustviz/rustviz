//! At most one installation of a reference on each path.
//! Retain only additions to the incoming set. An arm cannot
//! remove an earlier installation by moving out of its slot.
use super::*;

#[derive(Default)]
pub(in crate::steps::written) struct Installations {
    installed: BTreeSet<Slot>,
    added: Vec<Slot>,
}

impl Installations {
    pub(in crate::steps::written) fn install(&mut self, slot: Slot, span: Span) -> Check<()> {
        if !self.installed.insert(slot) {
            return Err((SecondReference, span));
        }
        self.added.push(slot);
        Ok(())
    }

    pub(super) fn start(&self) -> usize {
        self.added.len()
    }

    pub(super) fn leave(&mut self, before: usize, installed: &mut BTreeSet<Slot>) {
        for slot in self.added.drain(before..) {
            self.installed.remove(&slot);
            installed.insert(slot);
        }
    }

    pub(super) fn join(&mut self, installed: BTreeSet<Slot>) {
        self.added.extend(&installed);
        self.installed.extend(installed);
    }
}
