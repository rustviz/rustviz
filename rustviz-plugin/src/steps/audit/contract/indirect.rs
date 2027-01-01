//! Recover the object behind a starred dot from the chain of
//! deliveries. Keep the last description of each object even if
//! the address was handed on and an earlier name has gone away.
use super::*;
use history::Contents;
use written::Place;

impl Contract {
    // An arrow ending at a star delivers the inner value.
    pub(super) fn receives(&self, write: Id, slot: Slot) -> Result<Kind> {
        let ty = &self.columns[slot].kind;
        if !self.indirect.contains_key(&write) {
            return Ok(ty.clone());
        }
        let Kind::Mutable(base) = ty else {
            bail!("indirect write to nonmutable reference")
        };
        Ok(Kind::Value(base.clone()))
    }

    pub(super) fn contents(&mut self, f: &Function, h: &History) -> Result<()> {
        use Action::*;
        let mut latest = vec![None; f.bindings.len()];
        let mut addresses = BTreeMap::new();
        let mut mutable = BTreeSet::new();
        let mut received = 0;
        let mut writable = 0;
        for (id, e) in h.events.iter().enumerate() {
            let address = |k: Id| -> Result<Slot> {
                addresses.get(&k).copied().context("untraceable pointer")
            };
            let current = |root: Slot| -> Result<Contents> {
                let since = latest[root].context("no current contents")?;
                Ok(Contents { root, since })
            };
            let mut need = None;
            match &e.action {
                Enter { slot } => {
                    latest[*slot] = Some(id);
                    if reference(&f.bindings[*slot].ty) {
                        addresses.insert(id, *slot);
                    }
                }
                Borrow {
                    source,
                    access,
                    receipt,
                } => {
                    let root = if access.through {
                        address(*receipt)?
                    } else {
                        source.slot
                    };
                    addresses.insert(id, root);
                    let kind = h
                        .shared
                        .forwarded
                        .get(&id)
                        .and_then(|a| a.last())
                        .map_or(access.kind, |b| b.kind);
                    if kind != BorrowKind::Shared {
                        mutable.insert(id);
                    }
                }
                Write { target, input } => {
                    let ty = &f.bindings[target.slot].ty;
                    if reference(ty) {
                        if let Input::From(k) = *input {
                            if let Some(&place) = addresses.get(&k) {
                                addresses.insert(id, place);
                            } else if matches!(ty, Kind::Mutable(_)) {
                                ensure!(
                                    matches!(&h.events[k].action, Call { result, .. } if result == ty),
                                    "mutable address without a supplier"
                                );
                                // A signature gives a lifetime but no address.
                                addresses.insert(id, target.slot);
                                latest[target.slot] = Some(id);
                            }
                        }
                    } else {
                        latest[target.slot] = Some(id)
                    }
                }
                Read {
                    source,
                    receipt,
                    mode,
                } if reference(&f.bindings[source.slot].ty) => {
                    if let Some(&place) = addresses.get(receipt) {
                        addresses.insert(id, place);
                    }
                    if *mode == Mode::Move {
                        mutable.insert(id);
                    }
                }
                Load {
                    source, receipt, ..
                }
                | Store {
                    target: source,
                    receipt,
                    ..
                }
                | DropThrough {
                    target: source,
                    receipt,
                } => {
                    let v = &f.bindings[source.slot];
                    let root = address(*receipt)?;
                    let owner = &f.bindings[root];
                    let ty = match &v.ty {
                        Kind::Mutable(t) => Kind::Value(t.clone()),
                        Kind::Shared(t) if matches!(e.action, Load { .. }) => {
                            Kind::Value(t.clone())
                        }
                        _ => bail!("access without permission"),
                    };
                    let label = if reference(&owner.ty) {
                        // The pointer is either an input or the first
                        // recipient of a mutable result.
                        None
                    } else {
                        ensure!(ty == owner.ty, "different referent types");
                        Some(owner.label.clone())
                    };
                    match &e.action {
                        Load { result, direct, .. } => {
                            ensure!(!takes(&ty) && *result == ty, "indirect move");
                            let named = match h.events.get(id + 1).map(|e| &e.action) {
                                Some(Write {
                                    target,
                                    input: Input::From(k),
                                }) if *k == id && target.token == f.bindings[target.slot].token => {
                                    ensure!(f.bindings[target.slot].ty == ty, "wrong receipt type");
                                    Some(target.slot)
                                }
                                _ => None,
                            };
                            ensure!(*direct == named, "missing or invented direct receipt");
                        }
                        Store {
                            input: Input::From(k),
                            ..
                        } => ensure!(supply(f, h, *k)? == &ty, "wrong contents delivered"),
                        DropThrough { .. } => ensure!(drops(&ty), "unnecessary indirect drop"),
                        _ => {}
                    }
                    self.indirect.insert(
                        id,
                        (
                            Pointee {
                                pointer: v.label.clone(),
                                owner: label,
                            },
                            (!reference(&owner.ty)).then_some(owner.token),
                        ),
                    );
                    need = Some(current(root)?);
                    if matches!(e.action, Store { .. }) {
                        latest[root] = Some(id)
                    }
                }
                Read {
                    source: Place { slot, .. },
                    receipt,
                    ..
                }
                | Drop {
                    value: receipt,
                    cause: Cause::Exit(slot) | Cause::Replace(slot),
                } => {
                    let from = current(*slot)?;
                    if from.since != *receipt {
                        need = Some(from)
                    }
                    if matches!(
                        e.action,
                        Drop { .. }
                            | Read {
                                mode: Mode::Move,
                                ..
                            }
                    ) {
                        latest[*slot] = None
                    }
                }
                Call { args, .. } => {
                    let mut grants = Vec::new();
                    for input in args {
                        if let Input::From(k) = *input {
                            if mutable.contains(&k) {
                                grants.push(current(address(k)?)?)
                            }
                        }
                    }
                    if !grants.is_empty() {
                        ensure!(
                            h.shared.writable.get(&id) == Some(&grants),
                            "wrong mutable arguments"
                        );
                        writable += 1;
                        for old in grants {
                            ensure!(
                                latest[old.root].replace(id) == Some(old.since),
                                "two mutable arguments overlap"
                            )
                        }
                    }
                }
                _ => {}
            }
            if let Some(now) = need {
                ensure!(
                    h.shared.contents.get(&id) == Some(&now),
                    "wrong current contents"
                );
                received += 1
            }
        }
        ensure!(
            h.shared.contents.len() == received && h.shared.writable.len() == writable,
            "extra contents"
        );
        Ok(())
    }

    pub(super) fn load(
        &mut self,
        h: &History,
        id: Id,
        usage: ReadFor,
        target: Option<Site>,
    ) -> Result<()> {
        let Action::Load { source, .. } = h.events[id].action else {
            bail!("missing indirect read")
        };
        let (p, link) = self.indirect.get(&id).context("missing pointer")?;
        let word = Sentence::event(id, Claim::IndirectCopy(p.clone(), usage), source.token)
            .to(target)
            .to(*link);
        let column = &mut self.columns[source.slot];
        column.add(id, h.events[id].row, word, column.full);
        Ok(())
    }
    pub(super) fn saved(&mut self, h: &History, read: Id, write: Id, target: Place) -> Result<()> {
        let Action::Load {
            source,
            ref result,
            implicit: false,
            ..
        } = h.events[read].action
        else {
            bail!("no explicit load")
        };
        ensure!(
            read + 1 == write && h.events[read].row == h.events[write].row,
            "separated saved value"
        );
        self.load(h, read, ReadFor::Assignment, Some(target.token))?;
        let via = self.columns[source.slot].label.clone();
        let column = &mut self.columns[target.slot];
        let (claim, link) = if let Some((p, link)) = self.indirect.get(&write) {
            (
                Claim::IndirectWrite(p.clone(), result.clone(), WriteFrom::Saved(via)),
                *link,
            )
        } else {
            ensure!(
                *result == column.kind
                    && (target.slot == h.shared.contents[&read].root
                        || h.shared
                            .ends
                            .iter()
                            .any(|end| completion(h, end) == (read, usize::MAX))),
                "unexpected separate transfer"
            );
            (
                Claim::SavedCopy {
                    pointer: via,
                    owner: column.label.clone(),
                },
                None,
            )
        };
        let word = Sentence::event(write, claim, source.token)
            .to(Some(target.token))
            .to(link);
        column.add(write, h.events[write].row, word, column.full);
        Ok(())
    }
}
