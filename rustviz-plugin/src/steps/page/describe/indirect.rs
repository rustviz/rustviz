//! Put the star on the pointer used for this access. A solid
//! arrow attached to it carries the pointee, never the pointer.
use super::*;

// Show both pointer accesses. A saved copy into an ordinary
// variable can also have an intervening loan end. A copy straight
// into a new binding has no point at which to separate the two.
pub(super) fn separate(h: &History, read: Id, write: Id, target: Place) -> bool {
    matches!(h.events[read].action, Load { direct: None, .. })
        && (matches!(h.events[write].action, Store { .. })
            || h.shared.contents[&read].root == target.slot
            || h.ends_after(read))
}

impl Book<'_> {
    pub(super) fn pointed(&self, id: Id, slot: Slot) -> Pointee {
        let root = &self.f.bindings[self.h.shared.contents[&id].root];
        Pointee {
            pointer: self.f.bindings[slot].label.clone(),
            owner: (!root.ty.is_reference()).then(|| root.label.clone()),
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

    pub(super) fn read_through(&mut self, id: Id, source: Place) {
        let row = self.h.events[id].row;
        let from = self.pointed(id, source.slot);
        let receiver = self.to[id];
        let (usage, link) = match receiver {
            Destination::Store(write, p) if separate(self.h, id, write, p) => {
                (ReadFor::Assignment, Some(p.token))
            }
            Destination::Calculation => (ReadFor::Calculation, None),
            Destination::Unused if self.h.turns.iter().any(|t| t.input == Input::From(id)) => {
                (ReadFor::Test, None)
            }
            Destination::Unused => (ReadFor::Unused, None),
            _ => {
                let (port, to, link) = self.destination(receiver);
                let mut word = Word::new(
                    Fact::Event(id),
                    Claim::IndirectCopy(from, ReadFor::Transfer(to)),
                    source.token,
                );
                if let Some(s) = link {
                    word = word.also(s)
                }
                word = self.link_owner(id, word);
                let mut dots = vec![self.starred(id, source.slot, word.clone())];
                if let Destination::Store(write, target) = receiver {
                    dots.push(self.receipt(write, target, word.clone()))
                }
                self.transfer(row, Port::Column(source.slot), port, false, word, dots);
                return;
            }
        };
        let mut word = Word::new(
            Fact::Event(id),
            Claim::IndirectCopy(from, usage),
            source.token,
        );
        if let Some(s) = link {
            word = word.also(s)
        }
        let dot = self.starred(id, source.slot, self.link_owner(id, word));
        self.body.moments.push(Moment::dots(row, vec![dot]))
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
                owner: self.f.bindings[target.slot].label.clone(),
            }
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

    pub(super) fn transfer_through(
        &mut self,
        id: Id,
        from: Port,
        token: Site,
        ty: &Kind,
        write: Id,
        target: Place,
    ) {
        let src = match from {
            Port::Column(s) => WriteFrom::Binding(self.body.columns[s].label.clone()),
            Port::Function(i) => WriteFrom::Call(self.body.calls[&i].0.clone()),
            _ => unreachable!(),
        };
        let claim = Claim::IndirectWrite(self.pointed(write, target.slot), ty.clone(), src);
        let word = self.link_owner(
            write,
            Word::new(Fact::Event(id), claim, token).also(target.token),
        );
        let mut dots = vec![];
        if let Port::Column(s) = from {
            let after = if ty.moves() {
                Brush::Missing
            } else {
                self.access(s, (id, None))
            };
            dots.push(self.named(s, word.clone(), after))
        }
        dots.push(self.receipt(write, target, word.clone()));
        self.transfer(
            self.h.events[id].row,
            from,
            Port::Column(target.slot),
            ty.moves(),
            word,
            dots,
        );
    }
}
