//! Put the star on the pointer used for this access. A solid
//! arrow attached to it carries the pointee, never the pointer.
use super::*;

// Keep a written trail through projections only. A pointer not
// selecting any part has its ordinary parameter or result history.
pub(super) fn addresses(f: &Function, h: &History) -> BTreeMap<Id, (Referent, Vec<Site>)> {
    let mut out = BTreeMap::<Id, (Referent, Vec<Site>)>::new();
    for (&id, object) in &h.shared.targets {
        if object.path.is_empty() {
            continue;
        }
        let root = &f.bindings[object.root];
        let Write {
            ref input, target, ..
        } = h.events[id].action
        else {
            unreachable!()
        };
        let Input::From(k) = *input.address(&h.events) else {
            unreachable!()
        };
        let (Read {
            receipt,
            source,
            field,
            ..
        }
        | Borrow {
            receipt,
            source,
            field,
            ..
        }) = &h.events[k].action
        else {
            unreachable!()
        };
        let (prefix, mut steps) = out.get(receipt).cloned().unwrap_or_else(|| {
            let name = if object.call.is_none()
                && (!root.ty.is_reference() || !root.mutable && source.slot == object.root)
            {
                Referent::Local(root.label.clone())
            } else {
                referent(root)
            };
            (name, vec![root.token])
        });
        let name = if let Some(selection) = field {
            steps.extend([source.token, selection.token]);
            if let Referent::Local(base) = prefix {
                let component = &f.bindings[source.slot].members[selection.index];
                Referent::Local(crate::steps::words::part(&base, &component.name))
            } else {
                let (Kind::Mutable(t) | Kind::Shared(t)) = &f.bindings[target.slot].ty else {
                    unreachable!()
                };
                Referent::External(t.clone(), root.label.clone())
            }
        } else if let Referent::External(_, name) = prefix {
            let (Kind::Mutable(t) | Kind::Shared(t)) = &f.bindings[target.slot].ty else {
                unreachable!()
            };
            Referent::External(t.clone(), name)
        } else {
            prefix
        };
        out.insert(id, (name, steps));
    }
    out
}

impl Book<'_> {
    fn object_name(&self, object: &super::super::branch::Address) -> Referent {
        let root = &self.f.bindings[object.root];
        if object.path.is_empty() {
            if let Some((lo, _)) = object.call {
                return Referent::Result(self.view.names().calls[&lo].clone());
            }
            return referent(root);
        }
        let name = &root
            .members
            .iter()
            .find(|m| m.path == object.path)
            .unwrap()
            .name;
        if root.ty.is_reference() {
            Referent::Projected {
                base: object.call.map_or_else(
                    || root.label.clone(),
                    |(lo, _)| self.view.names().calls[&lo].clone(),
                ),
                input: object.call.is_none(),
                field: name.clone(),
            }
        } else {
            Referent::Local(crate::steps::words::part(&root.label, &name))
        }
    }
    pub(super) fn pointed(&self, id: Id) -> Pointee {
        let (Load {
            source: p, field, ..
        }
        | Store {
            target: p, field, ..
        }) = &self.h.events[id].action
        else {
            unreachable!()
        };
        let pointer = self.f.bindings[p.slot].label.clone();
        let field = field
            .as_ref()
            .map(|s| crate::steps::words::part(&pointer, &s.spelling));
        let mut alternatives: Vec<_> = self.view.objects(id).map(|p| self.object_name(p)).collect();
        let owner = if alternatives.len() == 1 {
            match alternatives.pop().unwrap() {
                Referent::Local(x) => Some(x),
                _ => None,
            }
        } else {
            None
        };
        Pointee {
            pointer,
            field,
            owner,
            alternatives,
        }
    }

    pub(super) fn link_owner(&self, id: Id, word: Word) -> Word {
        let several = self.view.objects(id).nth(1).is_some();
        self.view
            .objects(id)
            .filter(|p| several || !self.f.bindings[p.root].ty.is_reference())
            .fold(word, |w, p| {
                let site = p.call.map_or_else(
                    || self.f.bindings[p.root].token,
                    |(lo, hi)| self.file.range(lo, hi).unwrap(),
                );
                if w.pieces.contains(&site) {
                    w
                } else {
                    w.also(site)
                }
            })
    }

    pub(super) fn starred(&self, id: Id, slot: Slot, word: Word) -> Dot {
        let mut dot = self.named(slot, word, self.access(slot, (id, None)));
        dot.through = true;
        dot
    }

    // All other loads supply a transfer in the ordinary way.
    pub(super) fn lone_star(&self, id: Id, source: Place) -> Option<Dot> {
        let (usage, link) = match self.to[id] {
            Destination::Store(_, p) if self.view.separate(id) => {
                (ReadFor::Assignment, Some(p.token))
            }
            Destination::Calculation => (ReadFor::Calculation, None),
            Destination::Test => (ReadFor::Test, None),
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

    pub(super) fn receive_saved(&self, id: Id, target: Place, input: &Input) -> Dot {
        let Input::From(k) = *input else {
            unreachable!()
        };
        let via = matches!(self.h.events[id].action, Store { .. });
        let (_, dest, kind) = self.receiving(id, target);
        let (source, claim) = match &self.h.events[k].action {
            Read { source, .. } => {
                let var = &self.f.bindings[source.slot];
                let name = self.operand_name(k, source.slot);
                let ty = self.h.events[k]
                    .action
                    .selection()
                    .map_or_else(|| var.ty.clone(), |(_, s)| s.ty.clone());
                let claim = if via {
                    Claim::IndirectWrite(self.pointed(id), ty, WriteFrom::Value(name))
                } else {
                    Claim::Received(name, dest)
                };
                (source, claim)
            }
            Borrow { source, .. } => (source, Claim::Assigned(dest, kind)),
            Load { source, result, .. } => {
                let pointer = self.operand_name(k, source.slot);
                let claim = if via {
                    Claim::IndirectWrite(
                        self.pointed(id),
                        result.clone(),
                        WriteFrom::Saved(pointer),
                    )
                } else {
                    Claim::SavedCopy {
                        pointer,
                        owner: dest,
                    }
                };
                (source, claim)
            }
            _ => unreachable!(),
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
