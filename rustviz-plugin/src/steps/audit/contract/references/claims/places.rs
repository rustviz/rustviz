//! A lifetime bound can require that an input stay borrowed without
//! identifying the value reached by a returned pointer. Trace actual
//! pointer assignments backwards, independently of the loan family.
use super::*;
use crate::steps::words::{Delivery, Supply};

impl Application<'_> {
    fn address_source(&self, mut id: Id) -> Result<Id> {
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
                    access, receipt, ..
                } if access.through => receipt,
                Action::Borrow { .. } | Action::Enter { .. } | Action::Call { .. } => {
                    return Ok(id)
                }
                Action::Write {
                    input: Input::Constant,
                    ..
                } => return Ok(id),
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
        let from = self.address_source(receipt)?;
        let (owner, call) = match h.events[from].action {
            Action::Borrow { source, .. } => (Some(source.slot), None),
            Action::Call { path, .. } => (None, Some(path)),
            Action::Enter { .. }
            | Action::Write {
                input: Input::Constant,
                ..
            } => (None, None),
            _ => bail!("wrong origin at access"),
        };
        let (object, links) = h.indirect.get(&id).context("missing pointer access")?;
        ensure!(
            object == p && p.pointer == self.f.bindings[source.slot].label,
            "wrong name or owner behind pointer"
        );
        let links = match &h.events[id].action {
            Action::Load {
                index: Some(index), ..
            } => {
                let (first, rest) = links.split_first().context("missing brackets")?;
                ensure!(*first == index.brackets && p.element, "wrong slice element");
                rest
            }
            _ => {
                ensure!(!p.element, "element without an index");
                links.as_slice()
            }
        };
        if p.alternatives.is_empty() {
            let local = owner.map(|slot| &self.f.bindings[slot]);
            ensure!(
                p.owner.as_ref() == local.map(|b| &b.label)
                    && links.iter().copied().eq(local.map(|b| b.token)),
                "wrong object or link behind pointer"
            );
        } else {
            use crate::steps::words::Referent;
            let constant = p.alternatives.first() == Some(&Referent::Constant);
            let count = usize::from(constant);
            ensure!(
                links.len() + count == p.alternatives.len()
                    && p.alternatives.len() >= 2
                    && p.owner.is_none(),
                "missing alternatives"
            );
            let Some(&root) = h.targets.get(&receipt) else {
                ensure!(
                    owner.is_none()
                        && constant
                        && h.shared.references[&receipt].origin == history::Origin::Literal,
                    "missing constant"
                );
                return Ok(());
            };
            ensure!(
                owner.is_none_or(|slot| slot == root),
                "wrong choice of objects"
            );
            let binding = &self.f.bindings[root];
            let n = links
                .iter()
                .position(|&site| site == call.unwrap_or(binding.token))
                .context("missing pointer source")?;
            let target = &p.alternatives[n + count];
            ensure!(
                match (owner, call, target) {
                    (Some(_), None, Referent::Local(name)) => name == &binding.label,
                    (None, None, Referent::External(_, name)) =>
                        root < self.f.parameters && name == &binding.label,
                    (None, Some(_), Referent::Result(name)) =>
                        root >= self.f.parameters && *name == self.name(from)?,
                    _ => false,
                },
                "wrong possible object"
            );
        }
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
                        (Action::Read { source, .. }, WriteFrom::Value(name)) if k == write => {
                            *i < write
                                && self.h.events[*i].row < self.h.events[write].row
                                && *name == self.f.bindings[source.slot].label
                                && self.f.bindings[source.slot].ty == *ty
                                && word.sites.starts_with(&[source.token, target.token])
                        }
                        (Action::Call { .. }, WriteFrom::Call(name)) if k == *i => {
                            *name == self.name(*i)?
                        }
                        (Action::Save { choice, result, .. }, WriteFrom::Choice(keyword))
                            if k == write =>
                        {
                            result == ty
                                && matches!(*keyword, "if" | "match")
                                && self.h.turns.iter().any(|t| {
                                    t.fork.extent == *choice
                                        && t.start <= *i
                                        && *i < t.end
                                        && t.end <= write
                                        && self
                                            .file
                                            .keyword(choice.start, t.fork.test.start, keyword)
                                            .is_some_and(|site| word.sites.contains(&site))
                                })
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
