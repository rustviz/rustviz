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
        _ => h.shared.contents[&read].object.root == target.slot,
    };
    same || h.shared.ends_after(read)
}

// Carry names forward through the same sequence of deliveries as
// the student sees. Preserve every selector, even after a move.
pub(super) fn addresses(f: &Function, h: &History) -> BTreeMap<Id, (Referent, Vec<Site>)> {
    let mut result = BTreeMap::new();
    for (&id, r) in &h.shared.references {
        if r.origin == Origin::Literal {
            result.insert(id, (Referent::Literal, vec![]));
            continue;
        }
        let root = h.shared.targets[&id].root;
        let owner = &f.bindings[root];
        let start = || {
            let name = match &owner.ty {
                Kind::Value(_) => Referent::Local(owner.label.clone()),
                Kind::Mutable(t) | Kind::Shared(t) => Referent::External(t.clone()),
            };
            (name, vec![owner.token])
        };
        let (name, links) = match h.events[id].action {
            Enter { .. } => start(),
            Write {
                input: Input::From(k),
                ..
            } => {
                let (source, receipt) = match h.events[k].action {
                    Read {
                        source, receipt, ..
                    }
                    | Borrow {
                        source, receipt, ..
                    } => (source, receipt),
                    _ => unreachable!(),
                };
                let (mut name, mut links) = result.get(&receipt).cloned().unwrap_or_else(start);
                if let Some((_, field)) = h.events[k].action.selection() {
                    // The caller's value has no local owner. A
                    // selector written on the parameter can name
                    // it. Do not invent a route through a parameter
                    // already passed on to another binding.
                    let prefix = match &name {
                        Referent::Local(x) => Some(x),
                        Referent::External(_) if source.slot == root => Some(&owner.label),
                        Referent::External(_) => None,
                        Referent::Literal => unreachable!(),
                    };
                    name = if let Some(base) = prefix {
                        Referent::Local(format!(
                            "{}.{}",
                            base, f.bindings[source.slot].members[field.index].name
                        ))
                    } else {
                        let Kind::Value(t) = &field.ty else {
                            unreachable!()
                        };
                        Referent::External(t.clone())
                    };
                    links.extend([source.token, field.token]);
                }
                (name, links)
            }
            _ => unreachable!(),
        };
        result.insert(id, (name, links));
    }
    result
}

impl Book<'_> {
    pub(super) fn pointed(&self, id: Id) -> Pointee {
        let (slot, receipt, field) = match &self.h.events[id].action {
            Load {
                source: place,
                receipt,
                field,
                ..
            }
            | Store {
                target: place,
                receipt,
                field,
                ..
            }
            | DropThrough {
                target: place,
                receipt,
                field,
            } => (place.slot, *receipt, field),
            _ => unreachable!(),
        };
        let pointer = self.f.bindings[slot].label.clone();
        let mut owner = match &self.addresses[&receipt].0 {
            Referent::Local(name) => Some(name.clone()),
            _ => None,
        };
        let field = field.as_ref().map(|s| {
            if let Some(base) = &owner {
                owner = Some(format!(
                    "{}.{}",
                    base, self.f.bindings[slot].members[s.index].name
                ));
            }
            format!("{}.{}", pointer, s.spelling)
        });
        Pointee {
            pointer,
            field,
            owner,
        }
    }

    pub(super) fn link_owner(&self, id: Id, word: Word) -> Word {
        let root = &self.f.bindings[self.h.shared.contents[&id].object.root];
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
        let from = self.pointed(id);
        let mut word = Word::new(
            Fact::Event(id),
            Claim::IndirectCopy(from, usage),
            source.token,
        );
        word = self.link_field(id, word);
        if let Some(s) = link {
            let Destination::Store(w, _) = self.to[id] else {
                unreachable!()
            };
            word = self.link_field(w, word.also(s))
        }
        let p = self.h.events[id].action.selection().map(|(_, s)| s);
        Some(self.starred(
            id,
            self.body.groups.column(source.subject(p)),
            self.link_owner(id, word),
        ))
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
            Claim::IndirectWrite(self.pointed(id), result.clone(), WriteFrom::Saved(pointer))
        } else {
            Claim::SavedCopy {
                pointer,
                owner: self.operand_name(id, target.slot),
            }
        };
        let mut word = self.link_field(
            id,
            self.link_field(k, Word::new(Fact::Event(id), claim, source.token))
                .also(target.token),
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
        let ty = self.h.events[id]
            .action
            .destination_field()
            .map_or_else(|| Kind::Value(t.clone()), |s| s.ty.clone());
        let claim = Claim::IndirectWrite(self.pointed(id), ty, from);
        let word = self.link_owner(
            id,
            self.link_field(id, Word::new(Fact::Event(id), claim, target.token)),
        );
        self.receipt(id, target, word)
    }
}
