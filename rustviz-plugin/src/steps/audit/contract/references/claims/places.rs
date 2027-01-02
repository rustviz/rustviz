//! A lifetime bound can require that an input stay borrowed without
//! identifying the value reached by a returned pointer. Trace actual
//! pointer assignments backwards, independently of the loan family.
use super::*;
use crate::steps::words::{Delivery, Supply};

impl Application<'_> {
    fn address_source(
        &self,
        mut id: Id,
        mut path: &[usize],
        mut name: Option<String>,
    ) -> Result<(Id, Option<String>)> {
        loop {
            // Remove exactly the suffix supplied at this step. Its
            // spelling belongs to the binding used at this step.
            if let Some((source, field)) = self.h.events[id].action.selection() {
                let m = &self.f.bindings[source.slot].members[field.index];
                path = path
                    .strip_suffix(m.path.as_slice())
                    .context("different address path")?;
                name = Some(match name {
                    Some(rest) => crate::steps::audit::part(&m.name, &rest),
                    None => m.name.clone(),
                });
            }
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
                    ensure!(path.is_empty(), "missing selection");
                    return Ok((id, name));
                }
                _ => bail!("no source for this pointer"),
            };
            ensure!(next < id, "pointer source after use");
            id = next;
        }
    }

    fn place(&self, id: Id, p: &Pointee) -> Result<()> {
        let h = self.h;
        let (source, receipt, field) = match h.events[id].action {
            Action::Load {
                source,
                receipt,
                ref field,
                ..
            }
            | Action::Store {
                target: source,
                receipt,
                ref field,
                ..
            }
            | Action::DropThrough {
                target: source,
                receipt,
                ref field,
            } => (source, receipt, field),
            _ => bail!("no pointer at this event"),
        };
        let target = &h
            .shared
            .contents
            .get(&id)
            .context("missing reached place")?
            .object;
        let mut path = target.path.as_slice();
        let mut name = None;
        if let Some(field) = field {
            path = path
                .strip_suffix(field.path.as_slice())
                .context("wrong final field")?;
            name = Some(field.spelling.clone());
        }
        let (from, part) = self.address_source(receipt, path, name)?;
        let (owner, call) = match h.events[from].action {
            Action::Borrow { source, .. } => (Some(source.slot), None),
            Action::Call { path, .. } => (None, Some(path)),
            Action::Enter { .. } => (None, None),
            _ => bail!("wrong origin at access"),
        };
        let (object, links) = h.indirect.get(&id).context("missing pointer access")?;
        ensure!(
            object == p
                && p.pointer == self.f.bindings[source.slot].label
                && p.field
                    == field
                        .as_ref()
                        .map(|s| crate::steps::audit::part(&p.pointer, &s.spelling)),
            "wrong name or owner behind pointer"
        );
        let root = target.root;
        let binding = &self.f.bindings[root];
        ensure!(
            owner == matches!(binding.ty, Kind::Value(_)).then_some(root)
                && target.call == call.map(|_| from)
                && target == &h.shared.targets[&receipt].clone().select(field.as_ref()),
            "wrong pointer target"
        );
        let part = part.as_ref();
        let label = part.map_or_else(
            || binding.label.clone(),
            |x| crate::steps::audit::part(&binding.label, &x),
        );
        if p.alternatives.is_empty() {
            ensure!(
                p.owner == owner.map(|_| label)
                    && links.iter().copied().eq(owner.map(|_| binding.token)),
                "wrong object or link behind pointer"
            );
        } else {
            use crate::steps::words::Referent;
            ensure!(
                p.owner.is_none()
                    && p.alternatives.len() >= 2
                    && links.contains(&call.unwrap_or(binding.token))
                    && links.len() <= p.alternatives.len(),
                "wrong choice of objects"
            );
            let this = match (&binding.ty, target.call, part) {
                (Kind::Value(_), None, _) => Referent::Local(label),
                (_, call, Some(path)) => Referent::Projected {
                    base: if call.is_some() {
                        self.name(from)?
                    } else {
                        binding.label.clone()
                    },
                    field: path.clone(),
                    input: call.is_none(),
                },
                (Kind::Shared(t) | Kind::Mutable(t), None, None) if root < self.f.parameters => {
                    Referent::External(t.clone(), binding.label.clone())
                }
                (Kind::Shared(_) | Kind::Mutable(_), Some(_), None) => {
                    Referent::Result(self.name(from)?)
                }
                _ => bail!("wrong kind of alternative"),
            };
            ensure!(p.alternatives.contains(&this), "wrong possible object");
        }
        Ok(())
    }

    pub(super) fn indirect(&self, word: &Sentence) -> Result<()> {
        let Fact::Event(k) = word.fact else {
            return Ok(());
        };
        if let Claim::IndirectRead(_, usage) = &word.claim {
            let tag = self
                .h
                .turns
                .iter()
                .any(|t| t.input == Input::From(k) && tag_test(t));
            ensure!(
                tag == matches!(usage, ReadFor::Discriminant),
                "wrong purpose of indirect access"
            );
        }
        match &word.claim {
            Claim::IndirectRead(p, _)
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
                    target,
                    ref input,
                    ref field,
                    ..
                } = self.h.events[write].action
                else {
                    bail!("missing write through pointer")
                };
                self.place(write, p)?;
                ensure!(
                    matches!((&self.f.bindings[target.slot].ty, ty),
                    (Kind::Mutable(inner), Kind::Value(t)) if field.as_ref().map_or(t==inner,|s|s.ty==*ty)),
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
                        (Action::Load { source, field, .. }, WriteFrom::Saved(name))
                            if k == write =>
                        {
                            *name
                                == crate::steps::audit::selected_name(
                                    &self.f.bindings[source.slot].label,
                                    field.as_ref(),
                                )
                        }
                        (Action::Read { source, field, .. }, WriteFrom::Binding(name))
                            if k == *i =>
                        {
                            *name
                                == crate::steps::audit::selected_name(
                                    &self.f.bindings[source.slot].label,
                                    field.as_ref(),
                                )
                        }
                        (Action::Read { source, field, .. }, WriteFrom::Value(name))
                            if k == write =>
                        {
                            let binding = &self.f.bindings[source.slot];
                            let links = std::iter::once(source.token)
                                .chain(field.as_ref().map(|s| s.token))
                                .chain([target.token]);
                            *i < write
                                && self.h.events[*i].row < self.h.events[write].row
                                && *name
                                    == crate::steps::audit::selected_name(
                                        &binding.label,
                                        field.as_ref(),
                                    )
                                && field.as_ref().map_or(&binding.ty, |s| &s.ty) == ty
                                && word.sites.starts_with(&links.collect::<Vec<_>>())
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
