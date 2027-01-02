//! What reaches a use after a pointer has been used to write?
//! Follow actual pointer operands to a local or a distinct external
//! input. A call cuts identity at each mutable argument on return.
//! Such a cut leaves the caller's initialization receipt intact.
use super::*;

impl Walk<'_, '_> {
    pub(super) fn contents(&self, h: &mut History) -> Check<()> {
        let mut live = BTreeMap::new();
        for (id, event) in h.events.iter().enumerate() {
            let reaching = |root: Object| -> Check<Contents> {
                Ok(Contents {
                    root: root.slot(),
                    since: *live.get(&root).ok_or(bad(id, "no reaching contents"))?,
                })
            };
            match event.action {
                Enter { slot } => {
                    live.insert(Object::Binding(slot), id);
                }
                Write { target, .. } => {
                    let v = &self.outline.vars[target.slot];
                    if !v.kind.is_reference() {
                        live.insert(Object::Binding(target.slot), id);
                    } else {
                        let c = self
                            .carriers
                            .at(v.local, self.points[id])
                            .filter(|c| c.receipt == Some(id))
                            .ok_or(bad(id, "missing pointer installation"))?;
                        if let Some(object @ Object::Result { .. }) = c.root {
                            live.entry(object).or_insert(id);
                        }
                    }
                }
                Load {
                    source, receipt, ..
                }
                | DropThrough {
                    target: source,
                    receipt,
                }
                | Store {
                    target: source,
                    receipt,
                    ..
                } => {
                    let local = self.outline.vars[source.slot].local;
                    let pointer = self
                        .carriers
                        .at(local, self.points[id] - 1)
                        .filter(|c| c.receipt == Some(receipt))
                        .ok_or(bad(id, "access through wrong pointer"))?;
                    if pointer.origin == Some(Origin::Literal)
                        && pointer.root.is_none()
                        && matches!(event.action, Load { .. })
                    {
                        continue;
                    }
                    let root = pointer.root.ok_or(bad(id, "no referent"))?;
                    h.shared.contents.insert(id, reaching(root)?);
                    if matches!(event.action, Store { .. }) {
                        live.insert(root, id);
                    }
                }
                Call { .. } => {
                    if let Some(places) = self.writes.get(&id) {
                        let inputs = places
                            .iter()
                            .copied()
                            .map(reaching)
                            .collect::<Check<Vec<_>>>()?;
                        for place in places {
                            if live.insert(*place, id) == Some(id) {
                                return Err(bad(id, "overlapping mutable inputs"));
                            }
                        }
                        h.shared.writable.insert(id, inputs);
                    }
                }
                Read {
                    source: crate::steps::written::Place { slot, .. },
                    receipt,
                    ..
                }
                | Drop {
                    value: receipt,
                    cause: Cause::Exit(slot) | Cause::Replace(slot),
                } if !self.outline.vars[slot].kind.is_reference() => {
                    let c = reaching(Object::Binding(slot))?;
                    if c.since != receipt {
                        h.shared.contents.insert(id, c);
                    }
                    if matches!(
                        event.action,
                        Read {
                            mode: Mode::Move,
                            ..
                        } | Drop { .. }
                    ) {
                        live.remove(&Object::Binding(slot));
                    }
                }
                _ => {}
            }
        }
        Ok(())
    }
}
