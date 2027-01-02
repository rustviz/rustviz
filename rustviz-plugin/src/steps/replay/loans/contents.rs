//! What reaches a use after a pointer has been used to write?
//! Follow actual pointer operands to a local or a distinct external
//! input. A call cuts identity at each mutable argument on return.
//! Such a cut leaves the caller's initialization receipt intact.
use super::*;

// At each node store its own last installation and the maximum
// installation anywhere below it. A query sees every exact ancestor
// and the whole subtree of the final component.
#[derive(Default)]
struct Tree {
    exact: Option<Id>,
    latest: Option<Id>,
    children: BTreeMap<usize, Tree>,
}
impl Tree {
    fn install(&mut self, path: &[usize], id: Id) {
        self.latest = Some(id);
        let mut node = self;
        for &key in path {
            node = node.children.entry(key).or_default();
            node.latest = Some(id);
        }
        node.exact = Some(id);
    }
    fn reaching(&self, path: &[usize]) -> Option<Id> {
        let mut since = self.exact?;
        let mut node = self;
        for key in path {
            let Some(child) = node.children.get(key) else {
                return Some(since);
            };
            node = child;
            if let Some(k) = node.exact {
                since = since.max(k);
            }
        }
        Some(since.max(node.latest?))
    }
}

impl Walk<'_, '_> {
    pub(super) fn contents(&self, h: &mut History) -> Check<()> {
        let mut live = BTreeMap::<(Slot, Option<Id>), Tree>::new();
        for (id, event) in h.events.iter().enumerate() {
            let reaching = |object: &Object| -> Check<Contents> {
                let since = live
                    .get(&object.base())
                    .and_then(|t| t.reaching(&object.path))
                    .ok_or(bad(id, "no reaching contents"))?;
                Ok(Contents {
                    object: object.clone(),
                    since,
                })
            };
            match event.action {
                Enter { slot } => {
                    live.entry((slot, None)).or_default().install(&[], id);
                }
                Write { target, .. } => {
                    let v = &self.outline.vars[target.slot];
                    if !v.kind.is_reference() {
                        live.entry((target.slot, None))
                            .or_default()
                            .install(&[], id);
                    } else {
                        let c = self
                            .carriers
                            .at(v.local, self.points[id])
                            .filter(|c| c.receipt == Some(id))
                            .ok_or(bad(id, "missing pointer installation"))?;
                        if let Some(object) = c.root.as_ref().filter(|v| v.call.is_some()) {
                            if !live.contains_key(&object.base())
                                && (!object.path.is_empty() || object.root != target.slot)
                            {
                                return Err(bad(id, "missing earlier call receipt"));
                            }
                            live.entry(object.base()).or_insert_with(|| {
                                let mut root = Tree::default();
                                root.install(&[], id);
                                root
                            });
                        }
                    }
                }
                WriteField {
                    target, ref field, ..
                } => live
                    .get_mut(&(target.slot, None))
                    .ok_or(bad(id, "missing parent"))?
                    .install(&field.path, id),
                Load {
                    source,
                    receipt,
                    ref field,
                    ..
                }
                | DropThrough {
                    target: source,
                    receipt,
                    ref field,
                }
                | Store {
                    target: source,
                    receipt,
                    ref field,
                    ..
                } => {
                    let local = self.outline.vars[source.slot].local;
                    let base = self
                        .carriers
                        .at(local, self.points[id] - 1)
                        .filter(|c| c.receipt == Some(receipt))
                        .and_then(|c| c.root.as_ref())
                        .ok_or(bad(id, "access through wrong pointer"))?;
                    let p = base.clone().select(field.as_ref());
                    h.shared.contents.insert(id, reaching(&p)?);
                    if matches!(event.action, Store { .. }) {
                        live.get_mut(&p.base())
                            .ok_or(bad(id, "missing object"))?
                            .install(&p.path, id);
                    }
                }
                Call { .. } => {
                    if let Some(places) = self.writes.get(&id) {
                        let inputs = places.iter().map(reaching).collect::<Check<Vec<_>>>()?;
                        // A prefix immediately precedes its first descendant.
                        let mut sorted: Vec<_> = places.iter().collect();
                        sorted.sort_unstable();
                        if sorted.windows(2).any(|w| {
                            w[0].base() == w[1].base() && w[1].path.starts_with(&w[0].path)
                        }) {
                            return Err(bad(id, "overlapping mutable inputs"));
                        }
                        for place in places {
                            live.get_mut(&place.base())
                                .ok_or(bad(id, "missing mutable argument"))?
                                .install(&place.path, id);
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
                        Read { field: Some(f), .. } => Object::root(slot).select(Some(f)),
                        Drop {
                            cause: Cause::Field { index, .. },
                            ..
                        } => Object {
                            root: slot,
                            call: None,
                            path: self.outline.vars[slot].members[*index].path.clone(),
                        },
                        _ => Object::root(slot),
                    };
                    let c = reaching(&place)?;
                    if c.since != receipt {
                        h.shared.contents.insert(id, c);
                    }
                    if place.path.is_empty()
                        && matches!(
                            event.action,
                            Read {
                                mode: Mode::Move,
                                field: None,
                                ..
                            } | Drop { .. }
                        )
                    {
                        live.remove(&(slot, None));
                    }
                }
                _ => {}
            }
        }
        Ok(())
    }
}
