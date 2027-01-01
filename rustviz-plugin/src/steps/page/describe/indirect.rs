//! Put the star on the pointer used for this access. A solid
//! arrow attached to it carries the pointee, never the pointer.
use super::*;

// A copy arrow places both dots at the same height. Keep the
// two steps separate if we need that interval for a release or
// would put two dots on one column. Loading straight into a new
// binding always happens in one instruction.
pub(super) fn separate(h: &History, read: Id, write: Id, target: Place) -> bool {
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
        _ => h.shared.contents[&read].root == target.slot,
    };
    same || h.shared.ends_after(read)
}

impl Book<'_> {
    pub(super) fn pointed(&self, id: Id, slot: Slot) -> Pointee {
        let root = &self.f.bindings[self.h.shared.contents[&id].root];
        Pointee {
            pointer: self.f.bindings[slot].label.clone(),
            owner: (!root.ty.is_reference()).then(|| match self.h.shared.contents[&id].field {
                Some(i) => format!("{}.{}", root.label, root.members[i].name),
                None => root.label.clone(),
            }),
        }
    }

    pub(super) fn link_owner(&self, id: Id, word: Word) -> Word {
        let root = &self.f.bindings[self.h.shared.contents[&id].root];
        if root.ty.is_reference() {
            word
        } else {
            word.also(root.token)
        }
    }

    pub(super) fn starred(&self, id: Id, slot: Slot, word: Word) -> Dot {
        let mut dot = self.named(slot, word, self.access(slot, (id, None)));
        dot.through = true;
        dot
    }

    // All other loads supply a transfer in the ordinary way.
    pub(super) fn lone_star(&self, id: Id, source: Place) -> Option<Dot> {
        let (usage, link) = match self.to[id] {
            Destination::Store(write, p) if separate(self.h, id, write, p) => {
                (ReadFor::Assignment, Some(p.token))
            }
            Destination::Calculation => (ReadFor::Calculation, None),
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
            let Destination::Store(w, _) = self.to[id] else {
                unreachable!()
            };
            word = self.link_field(w, word.also(s))
        }
        Some(self.starred(id, source.slot, self.link_owner(id, word)))
    }

    pub(super) fn receive_copy(&self, id: Id, target: Place, input: &Input) -> Dot {
        let Input::From(k) = *input else {
            unreachable!()
        };
        let Load {
            source, ref result, ..
        } = self.h.events[k].action
        else {
            unreachable!()
        };
        let pointer = self.f.bindings[source.slot].label.clone();
        let via = matches!(self.h.events[id].action, Store { .. });
        let claim = if via {
            Claim::IndirectWrite(
                self.pointed(id, target.slot),
                result.clone(),
                WriteFrom::Saved(pointer),
            )
        } else {
            Claim::SavedCopy {
                pointer,
                owner: self.operand_name(id, target.slot),
            }
        };
        let mut word = self.link_field(
            id,
            Word::new(Fact::Event(id), claim, source.token).also(target.token),
        );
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
