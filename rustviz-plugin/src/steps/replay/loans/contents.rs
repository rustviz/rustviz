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
        let install = |live: &mut BTreeMap<Slot, Id>,
                       installed: &mut BTreeMap<Subject, Id>,
                       p: Subject,
                       id| {
            if p.field.is_some() {
                installed.insert(Subject::root(p.slot), id);
                installed.insert(p, id);
            } else {
                live.insert(p.slot, id);
            }
        };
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
                    install(
                        &mut live,
                        &mut installed,
                        Subject::member(target.slot, field.index),
                        id,
                    );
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
                        install(&mut live, &mut installed, root, id);
                    }
                }
                Call { .. } => {
                    if let Some(places) = self.writes.get(&id) {
                        let inputs = places
                            .iter()
                            .copied()
                            .map(reaching)
                            .collect::<Check<Vec<_>>>()?;
                        // Sorting places the parent immediately before
                        // its first child, and duplicate places together.
                        let mut ordered = places.clone();
                        ordered.sort_unstable();
                        if ordered.windows(2).any(|w| w[0].overlaps(w[1])) {
                            return Err(bad(id, "overlapping mutable inputs"));
                        }
                        for &place in places {
                            install(&mut live, &mut installed, place, id);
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
