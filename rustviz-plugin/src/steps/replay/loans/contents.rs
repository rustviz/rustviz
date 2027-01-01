//! What reaches a use after a pointer has been used to write?
//! Follow actual pointer operands to a local or a distinct external
//! input. A call cuts identity at each mutable argument on return.
//! Such a cut leaves the caller's initialization receipt intact.
use super::*;

impl Walk<'_, '_> {
    pub(super) fn contents(&self, h: &mut History) -> Check<()> {
        let mut live = BTreeMap::<Slot, Id>::new();
        // A projected assignment supersedes an earlier whole description
        // for precisely two addresses. A later whole operation wins again.
        let mut installed = BTreeMap::<Subject, Id>::new();
        for (id, event) in h.events.iter().enumerate() {
            let reaching = |place: Subject| -> Check<Contents> {
                let root = place.slot;
                Ok(Contents {
                    root,
                    field: place.field,
                    since: *live
                        .get(&root)
                        .ok_or(bad(id, "no reaching contents"))?
                        .max(installed.get(&place).unwrap_or(&0)),
                })
            };
            match event.action {
                Enter { slot } => {
                    live.insert(slot, id);
                }
                Write { target, .. } if !self.outline.vars[target.slot].kind.is_reference() => {
                    live.insert(target.slot, id);
                }
                WriteField {
                    target, ref field, ..
                } => {
                    reaching(Subject::root(target.slot))?;
                    installed.insert(Subject::root(target.slot), id);
                    installed.insert(Subject::member(target.slot, field.index), id);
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
                        .get(&local)
                        .filter(|c| c.receipt == Some(receipt))
                        .ok_or(bad(id, "access through wrong pointer"))?;
                    let root = pointer.root.ok_or(bad(id, "no referent"))?;
                    h.shared.contents.insert(id, reaching(root)?);
                    if matches!(event.action, Store { .. }) {
                        if root.field.is_some() {
                            return Err(bad(id, "write through shared field reference"));
                        }
                        live.insert(root.slot, id);
                    }
                }
                Call { .. } => {
                    if let Some(places) = self.writes.get(&id) {
                        let inputs = places
                            .iter()
                            .copied()
                            .map(Subject::root)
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
                    cause: Cause::Exit(slot) | Cause::Replace(slot) | Cause::Field { slot, .. },
                } if !self.outline.vars[slot].kind.is_reference() => {
                    let place = match &event.action {
                        Read { field: Some(f), .. } => Subject::member(slot, f.index),
                        Drop {
                            cause: Cause::Field { index, .. },
                            ..
                        } => Subject::member(slot, *index),
                        _ => Subject::root(slot),
                    };
                    let c = reaching(place)?;
                    if c.since != receipt {
                        h.shared.contents.insert(id, c);
                    }
                    if place.field.is_none()
                        && matches!(
                            event.action,
                            Read {
                                mode: Mode::Move,
                                field: None,
                                ..
                            } | Drop { .. }
                        )
                    {
                        live.remove(&slot);
                    }
                }
                _ => {}
            }
        }
        Ok(())
    }
}
