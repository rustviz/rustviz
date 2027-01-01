//! Rebuild addresses by unwinding deliveries. The loan graph
//! alone cannot say which field of a shared pointer was passed on.
use super::*;
use chains::Sources;
use history::Object;
use written::Place;

pub(super) struct Objects {
    pub contents: BTreeMap<Id, Contents>,
    pub writable: BTreeMap<Id, Vec<Contents>>,
    pub indirect: BTreeMap<Id, (Pointee, Option<Site>)>,
    pub targets: BTreeMap<Id, Object>,
    pub referents: BTreeMap<Id, (Referent, Vec<Site>)>,
}

impl Basis<'_> {
    /// Follow every selection, including those with no BorrowSet
    /// entry. Check the type on both sides of every link.
    fn trace(&self, s: &Sources, mut next: Id) -> Result<(Object, Referent, Vec<Site>)> {
        use Action::*;
        let b = &self.f.bindings;
        let mut steps = vec![];
        let result = s.references.get(&next).context("no final pointer")?.slot;
        let root = loop {
            let supplier = s.references.get(&next).context("unknown supplier")?;
            let (Kind::Shared(want) | Kind::Mutable(want)) = &b[supplier.slot].ty else {
                bail!("not a pointer")
            };
            let k = match self.events[next].action {
                Enter { slot } if slot == supplier.slot && slot < self.f.parameters => break slot,
                Write {
                    target,
                    input: Input::From(k),
                } if target.slot == supplier.slot && k < next => k,
                _ => bail!("no address supplier"),
            };
            let (source, field, receipt, through) = match &self.events[k].action {
                Borrow {
                    source,
                    field,
                    receipt,
                    access,
                } => (source, field, *receipt, access.through),
                Read {
                    source,
                    field,
                    receipt,
                    mode,
                } if field.is_none() || *mode == Mode::Share => (source, field, *receipt, true),
                _ => bail!("not an address"),
            };
            ensure!(receipt < k, "cycle in addresses");
            let owner = &b[source.slot];
            ensure!(reference(&owner.ty) == through, "address depth");
            if let Some(f) = field {
                let m = owner.members.get(f.index).context("unknown component")?;
                ensure!(
                    m.definition == f.definition && m.visible && f.ty == Kind::Value(want.clone()),
                    "mistyped field address"
                );
                ensure!(f.path == m.path, "wrong chain of field indices");
                steps.push((&m.path, &m.name, *source, f.token));
            } else {
                let (Kind::Value(t) | Kind::Mutable(t) | Kind::Shared(t)) = &owner.ty;
                ensure!(want == t, "incompatible pointee");
            }
            if !through {
                break source.slot;
            }
            ensure!(
                s.references
                    .get(&receipt)
                    .is_some_and(|r| r.slot == source.slot),
                "wrong pointer"
            );
            next = receipt;
        };
        // A path from an input has a stable written name only
        // when its first selection was on that input. A move
        // can already have taken the pointer out of this slot.
        let input_selected = steps.last().is_some_and(|step| step.2.slot == root);
        let mut name = b[root].label.clone();
        let mut links = vec![b[root].token];
        let mut path = vec![];
        for (index, member, base, token) in steps.into_iter().rev() {
            name.push('.');
            name.push_str(member);
            path.extend_from_slice(index);
            links.extend([base.token, token]);
        }
        let referent = if reference(&b[root].ty) && !input_selected {
            let (Kind::Shared(t) | Kind::Mutable(t)) = &b[result].ty else {
                bail!("no external object")
            };
            Referent::External(t.clone())
        } else {
            Referent::Local(name)
        };
        Ok((Object { root, path }, referent, links))
    }

    pub(super) fn objects(
        &self,
        sources: &Sources,
        forwarded: &BTreeMap<Id, Vec<Forward>>,
        children: &[Vec<members::Child>],
    ) -> Result<Objects> {
        let f = self.f;
        use Action::*;

        let mut latest = vec![None; f.bindings.len()];
        let mut opaque = BTreeMap::<Object, Id>::new();
        let mut contents = BTreeMap::new();
        let mut writable = BTreeMap::new();
        let mut indirect = BTreeMap::new();
        let mut targets = BTreeMap::new();
        let mut referents = BTreeMap::new();
        for (&receipt, r) in &sources.references {
            if r.origin == Origin::Literal {
                referents.insert(receipt, (Referent::Literal, vec![]));
            } else {
                let (p, name, links) = self.trace(sources, receipt)?;
                targets.insert(receipt, p);
                referents.insert(receipt, (name, links));
            }
        }
        let address = |id| targets.get(&id).cloned().context("untraceable address");
        for (id, e) in self.events.iter().enumerate() {
            // A field can keep its own receipt while a contained
            // field gets a new one. Inspect both the actual receipt
            // and the most recent change on any comparable path.
            let current = |object: Object| -> Result<Contents> {
                let root = object.root;
                let last = latest[root].context("no current contents")?;
                let since = if !object.path.is_empty() {
                    let base = if reference(&f.bindings[root].ty) {
                        ensure!(
                            root < f.parameters
                                && matches!(self.events[root].action,Enter{slot} if slot==root),
                            "external root"
                        );
                        root
                    } else {
                        let index = f.bindings[root]
                            .members
                            .iter()
                            .position(|m| m.path == object.path)
                            .context("unknown addressed field")?;
                        let c = children[root].get(index).context("missing field")?;
                        let (State::Full(k) | State::Partial(k)) = c.before(id)? else {
                            bail!("no contents in field")
                        };
                        k
                    };
                    opaque
                        .iter()
                        .filter_map(|(p, &k)| {
                            (p.root == root && p.path.iter().zip(&object.path).all(|(a, b)| a == b))
                                .then_some(k)
                        })
                        .fold(base, Id::max)
                } else {
                    last
                };
                Ok(Contents { object, since })
            };
            let mut need = None;
            match &e.action {
                Enter { slot } => latest[*slot] = Some(id),
                WriteField { target, .. } | Write { target, .. }
                    if !reference(&f.bindings[target.slot].ty) =>
                {
                    latest[target.slot] = Some(id);
                    if let WriteField { field, .. } = &e.action {
                        opaque.insert(
                            Object {
                                root: target.slot,
                                path: field.path.clone(),
                            },
                            id,
                        );
                    }
                }
                Read { source, .. } if reference(&f.bindings[source.slot].ty) => {}

                Load {
                    source,
                    receipt,
                    field,
                    ..
                }
                | Store {
                    target: source,
                    receipt,
                    field,
                    ..
                }
                | DropThrough {
                    target: source,
                    receipt,
                    field,
                } => {
                    let v = &f.bindings[source.slot];
                    let mut root = address(*receipt)?;
                    let owner = &f.bindings[root.root];
                    let mut label = match &referents[receipt].0 {
                        Referent::Local(name) => Some(name.clone()),
                        Referent::External(_) => None,
                        _ => bail!("literal target"),
                    };
                    let base = match &v.ty {
                        Kind::Mutable(t) => t,
                        Kind::Shared(t) if matches!(e.action, Load { .. }) => t,
                        _ => bail!("access without permission"),
                    };
                    let ty = match field {
                        None => Kind::Value(base.clone()),
                        Some(s) => {
                            let m = v.members.get(s.index).context("unknown field")?;
                            ensure!(
                                m.definition == s.definition && m.visible,
                                "wrong projected object"
                            );
                            root.path.extend_from_slice(&m.path);
                            label = label.map(|base| format!("{base}.{}", m.name));
                            s.ty.clone()
                        }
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
                        Store {
                            input: Input::From(k),
                            ..
                        } => ensure!(
                            supply(f, self.events, *k)? == &ty,
                            "wrong contents delivered"
                        ),
                        DropThrough { .. } => ensure!(drops(&ty), "unnecessary indirect drop"),
                        _ => {}
                    }
                    indirect.insert(
                        id,
                        (
                            Pointee {
                                pointer: v.label.clone(),
                                field: field
                                    .as_ref()
                                    .map(|s| format!("{}.{}", v.label, s.spelling)),
                                owner: label,
                            },
                            (!reference(&owner.ty)).then_some(owner.token),
                        ),
                    );

                    need = Some(current(root.clone())?);
                    if matches!(e.action, Store { .. }) {
                        latest[root.root] = Some(id);
                        opaque.insert(root, id);
                    }
                }
                Read {
                    source: Place { slot, .. },
                    receipt,
                    ..
                }
                | Drop {
                    value: receipt,
                    cause: Cause::Exit(slot) | Cause::Replace(slot) | Cause::Field { slot, .. },
                } => {
                    let index = match &e.action {
                        Read { field, .. } => field.as_ref().map(|s| s.index),
                        Drop {
                            cause: Cause::Field { index, .. },
                            ..
                        } => Some(*index),
                        _ => None,
                    };
                    let mut p = Object::root(*slot);
                    if let Some(i) = index {
                        p.path.clone_from(
                            &f.bindings[*slot]
                                .members
                                .get(i)
                                .context("absent selected contents")?
                                .path,
                        );
                    }
                    let old = current(p)?;
                    if old.since != *receipt {
                        need = Some(old);
                    }
                    if index.is_none()
                        && matches!(
                            e.action,
                            Drop { .. }
                                | Read {
                                    mode: Mode::Move,
                                    ..
                                }
                        )
                    {
                        latest[*slot] = None;
                    }
                }
                Call { args, .. } => {
                    let mut grants = vec![];
                    let mut granted = BTreeSet::new();
                    let mut prefixes = BTreeSet::new();
                    for input in args {
                        let Input::From(k) = *input else { continue };
                        let p = match &self.events[k].action {
                            Borrow {
                                source,
                                receipt,
                                access,
                                field,
                            } => {
                                let mode = forwarded
                                    .get(&k)
                                    .and_then(|v| v.last())
                                    .map_or(access.kind, |s| s.kind);
                                if mode == BorrowKind::Shared {
                                    continue;
                                }
                                let mut p = if access.through {
                                    address(*receipt)?
                                } else {
                                    Object::root(source.slot)
                                };
                                if let Some(field) = field {
                                    p.path.extend_from_slice(&field.path);
                                }
                                p
                            }
                            Read {
                                source,
                                receipt,
                                mode: Mode::Move,
                                field: None,
                            } if matches!(f.bindings[source.slot].ty, Kind::Mutable(_)) => {
                                address(*receipt)?
                            }
                            _ => continue,
                        };
                        ensure!(!prefixes.contains(&p), "overlapping mutable arguments");
                        let mut prefix = Object::root(p.root);
                        for index in &p.path {
                            ensure!(!granted.contains(&prefix), "mutable parent argument");
                            prefixes.insert(prefix.clone());
                            prefix.path.push(*index);
                        }
                        ensure!(granted.insert(p.clone()), "duplicate mutable grant");
                        grants.push(current(p)?);
                    }
                    if !grants.is_empty() {
                        for old in &grants {
                            latest[old.object.root] = Some(id);
                            opaque.insert(old.object.clone(), id);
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
            indirect,
            targets,
            referents,
        })
    }
}
