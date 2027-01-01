//! Recover the object behind a starred dot from the chain of
//! deliveries. Keep the last description of each object even if
//! the address was handed on and an earlier name has gone away.
use super::*;
use chains::Sources;
use written::Place;

pub(super) struct Objects {
    pub contents: BTreeMap<Id, Contents>,
    pub writable: BTreeMap<Id, Vec<Contents>>,
    pub indirect: BTreeMap<Id, (Pointee, Option<Site>)>,
    pub targets: BTreeMap<Id, Slot>,
    pub weakened: BTreeSet<Id>,
}

impl Sources {
    // The lifetime relation identifies obligations, never the
    // actual place behind a returned pointer. Give the result its
    // own contents starting at the first installation, and follow
    // that identity across copies, moves and later reborrows.
    fn address(&self, receipt: Id, places: &BTreeMap<Id, Slot>) -> Result<Slot> {
        let r = self
            .references
            .get(&receipt)
            .context("untraceable pointer")?;
        match r.origin {
            Origin::Parameter(slot) => Ok(slot),
            Origin::Literal => bail!("no object for a literal"),
            Origin::Result(call) => places.get(&call).copied().context("no result place"),
            Origin::Issue(head) => {
                if let Some(call) = self.returned_by.get(&head) {
                    return places.get(call).copied().context("no reborrowed place");
                }
                let root = &self.loans[&self.paths[&head][0]];
                match self.references.get(&root.receipt).map(|r| r.origin) {
                    None => Ok(root.owner),
                    Some(Origin::Parameter(slot)) => Ok(slot),
                    _ => bail!("missing root of pointer"),
                }
            }
        }
    }
}

impl Basis<'_> {
    pub(super) fn objects(
        &self,
        sources: &Sources,
        forwarded: &BTreeMap<Id, Vec<Forward>>,
    ) -> Result<Objects> {
        let f = self.f;
        use Action::*;
        let mut latest = vec![None; f.bindings.len()];
        let mut contents = BTreeMap::new();
        let mut writable = BTreeMap::new();
        let mut weakened = BTreeSet::new();
        let mut indirect = BTreeMap::new();
        // The object named beside a reference and the one reached
        // through it in a later operation must be the same.
        let mut targets = BTreeMap::new();
        let mut places = BTreeMap::new();
        for (&receipt, r) in &sources.references {
            if let Origin::Result(call) = r.origin {
                places.entry(call).or_insert(r.slot);
            }
            if r.origin != Origin::Literal {
                targets.insert(receipt, sources.address(receipt, &places)?);
            }
        }
        let address = |receipt| targets.get(&receipt).copied().context("missing object");
        // A value-producing operation and its use have independent
        // types. A new address has its own adjustment and slot rules.
        let deliver = |input: &Input, ty: &Kind| -> Result<()> {
            if let Input::From(id) = *input {
                ensure!(supply(f, self.events, id)? == ty, "wrong receiving type");
            }
            Ok(())
        };
        for (id, e) in self.events.iter().enumerate() {
            let current = |root: Slot| -> Result<Contents> {
                let since = latest[root].context("no current contents")?;
                Ok(Contents { root, since })
            };
            let mut need = None;
            match &e.action {
                Enter { slot } => latest[*slot] = Some(id),
                Write { target, input } => {
                    // Receipt of a returned address is checked with its
                    // selected obligations. The copied referent of Index
                    // is checked at its separate read (chains::coverage).
                    if !reference(&f.bindings[target.slot].ty)
                        && !matches!(input,Input::From(k) if sources.results.contains_key(k))
                    {
                        deliver(input, &f.bindings[target.slot].ty)?;
                    }
                    latest[target.slot] = Some(id);
                }
                Return { input } if !reference(&f.result) => deliver(input, &f.result)?,
                Read { source, .. } if reference(&f.bindings[source.slot].ty) => {}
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
                        // Incoming and returned places have no known local owner.
                        None
                    } else {
                        ensure!(ty == owner.ty, "different referent types");
                        Some(owner.label.clone())
                    };
                    match &e.action {
                        Load { result, direct, .. } => {
                            ensure!(!takes(&ty) && *result == ty, "indirect move");
                            let named = match self.events.get(id + 1).map(|e| &e.action) {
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
                        Store { input, .. } => deliver(input, &ty)?,
                        DropThrough { .. } => ensure!(drops(&ty), "unnecessary indirect drop"),
                        _ => {}
                    }
                    indirect.insert(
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
                    if !matches!(
                        e.action,
                        Read {
                            mode: Mode::Copy | Mode::Update | Mode::Discriminant,
                            ..
                        }
                    ) {
                        latest[*slot] = None
                    }
                }
                Call { args, views, .. } => {
                    let mut grants = Vec::new();
                    for (n, input) in args.iter().enumerate() {
                        let Input::From(k) = *input else { continue };
                        if let Borrow { access, .. } | Lend { access, .. } = self.events[k].action {
                            let last = forwarded
                                .get(&k)
                                .and_then(|s| s.last())
                                .map_or(access.kind, |s| s.kind);
                            if last == BorrowKind::Shared
                                || matches!(views.get(&n), Some(history::View::SavedPointer))
                            {
                                if access.kind == BorrowKind::Mutable {
                                    weakened.insert(k);
                                }
                                continue;
                            }
                        }
                        let root = match self.events[k].action {
                            Borrow {
                                source,
                                receipt,
                                access,
                            } => {
                                if access.through {
                                    address(receipt)?
                                } else {
                                    source.slot
                                }
                            }
                            Read {
                                source,
                                receipt,
                                mode: Mode::Move,
                            } if matches!(f.bindings[source.slot].ty, Kind::Mutable(_)) => {
                                address(receipt)?
                            }
                            _ => continue,
                        };
                        grants.push(current(root)?);
                    }
                    if !grants.is_empty() {
                        for old in &grants {
                            ensure!(
                                latest[old.root].replace(id) == Some(old.since),
                                "two mutable arguments overlap"
                            )
                        }
                        writable.insert(id, grants);
                    }
                }
                _ => {}
            }
            if let Some(now) = need {
                contents.insert(id, now);
            }
        }
        Ok(Objects {
            contents,
            writable,
            weakened,
            indirect,
            targets,
        })
    }
}
