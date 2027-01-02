//! Put the star on the pointer used for this access. A solid
//! arrow attached to it carries the pointee, never the pointer.
use super::*;

// A horizontal arrow commits both columns at one height. Also
// split a copy through a pointer when the stars would coincide
// or the borrow must end between the read and the write.
impl Book<'_> {
    pub(super) fn separate(&self, read: Id, write: Id, target: Place) -> bool {
        let h = self.h;
        if matches!(
            h.events[read].action,
            Read { .. } | Borrow { .. } | Load { .. }
        ) && h.events[read].row != delivery_row(self.file, h, write)
        {
            return true;
        }
        let Load {
            source,
            direct: None,
            ..
        } = h.events[read].action
        else {
            return false;
        };
        let same = match h.events[write].action {
            Store { .. } => source.slot == target.slot,
            _ => self.plan.objects[&source.token.start].contains(&target.slot),
        };
        same || self.plan.end_after(h, read)
    }

    fn objects(&self, id: Id) -> impl Iterator<Item = &crate::steps::written::Binding> {
        let (Load { source, .. } | Store { target: source, .. }) = self.h.events[id].action else {
            unreachable!()
        };
        self.plan.objects[&source.token.start]
            .iter()
            .map(|&s| &self.f.bindings[s])
    }
    pub(super) fn pointed(&self, id: Id, slot: Slot) -> Pointee {
        let objects: Vec<_> = self.objects(id).collect();
        let (owner, alternatives) = match objects.as_slice() {
            [b] => ((!b.ty.is_reference()).then(|| b.label.clone()), vec![]),
            _ => (None, objects.into_iter().map(referent).collect()),
        };
        Pointee {
            pointer: self.f.bindings[slot].label.clone(),
            owner,
            alternatives,
        }
    }

    pub(super) fn link_owner(&self, id: Id, word: Word) -> Word {
        let several = self.objects(id).nth(1).is_some();
        self.objects(id)
            .filter(|b| several || !b.ty.is_reference())
            .fold(word, |w, b| w.also(b.token))
    }

    pub(super) fn starred(&self, id: Id, slot: Slot, word: Word) -> Dot {
        let mut dot = self.named(slot, word, self.access(slot, (id, None)));
        dot.through = true;
        dot
    }

    // All other loads supply a transfer in the ordinary way.
    pub(super) fn lone_star(&self, id: Id, source: Place) -> Option<Dot> {
        let (usage, link) = match self.to[id] {
            Destination::Store(write, p) if self.separate(id, write, p) => {
                (ReadFor::Assignment, Some(p.token))
            }
            Destination::Calculation => (ReadFor::Calculation, None),
            Destination::Test => (ReadFor::Test, None),
            Destination::Unused => (ReadFor::Unused, None),
            _ => return None,
        };
        let from = self.pointed(id, source.slot);
        let mut word = Word::new(
            Fact::Event(id),
            Claim::IndirectCopy(from, usage),
            source.token,
        );
        if let Some(s) = link {
            word = word.also(s)
        }
        Some(self.starred(id, source.slot, self.link_owner(id, word)))
    }

    pub(super) fn receive_saved(&self, id: Id, target: Place, input: &Input) -> Dot {
        let Input::From(k) = *input else {
            unreachable!()
        };
        let via = matches!(self.h.events[id].action, Store { .. });
        let dest = &self.f.bindings[target.slot];
        let (source, claim) = match &self.h.events[k].action {
            Read { source, .. } => {
                let var = &self.f.bindings[source.slot];
                let claim = if via {
                    Claim::IndirectWrite(
                        self.pointed(id, target.slot),
                        var.ty.clone(),
                        WriteFrom::Value(var.label.clone()),
                    )
                } else {
                    Claim::Received(var.label.clone(), dest.label.clone())
                };
                (source, claim)
            }
            Borrow { source, .. } => (source, Claim::Assigned(dest.label.clone(), dest.ty.clone())),
            Load { source, result, .. } => {
                let pointer = self.f.bindings[source.slot].label.clone();
                let claim = if via {
                    Claim::IndirectWrite(
                        self.pointed(id, target.slot),
                        result.clone(),
                        WriteFrom::Saved(pointer),
                    )
                } else {
                    Claim::SavedCopy {
                        pointer,
                        owner: dest.label.clone(),
                    }
                };
                (source, claim)
            }
            _ => unreachable!(),
        };
        let mut word = Word::new(Fact::Event(id), claim, source.token).also(target.token);
        if via {
            word = self.link_owner(id, word)
        }
        self.receipt(id, target, word)
    }

    pub(super) fn store_result(&self, id: Id, target: Place, input: &Input) -> Dot {
        let Kind::Mutable(t) = &self.f.bindings[target.slot].ty else {
            unreachable!()
        };
        let from = if matches!(input, Input::Computed(_)) {
            WriteFrom::Calculation
        } else {
            WriteFrom::Literal
        };
        let claim =
            Claim::IndirectWrite(self.pointed(id, target.slot), Kind::Value(t.clone()), from);
        let word = self.link_owner(id, Word::new(Fact::Event(id), claim, target.token));
        self.receipt(id, target, word)
    }
}
