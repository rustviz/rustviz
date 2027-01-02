//! Recover the object behind a starred dot from the chain of
//! deliveries. Keep the last description of each object even if
//! the address was handed on and an earlier name has gone away.
use super::*;
use chains::Sources;
use written::Place;

pub(super) struct Objects {
    pub contents: BTreeMap<Id, Contents>,
    pub writable: BTreeMap<Id, Vec<Contents>>,
    pub targets: BTreeMap<Id, Slot>,
    pub weakened: BTreeSet<Id>,
}

// For an unknown result the first *receipt* distinguishes successive
// deliveries to one name. A move preserves that receipt.
type Address = (Slot, Option<Id>);

impl Sources {
    // The lifetime relation identifies obligations, never the
    // actual place behind a returned pointer. Give the result its
    // own contents starting at the first installation, and follow
    // that identity across copies, moves and later reborrows.
    fn address(&self, receipt: Id, places: &BTreeMap<Id, Address>) -> Result<Address> {
        let r = self
            .references
            .get(&receipt)
            .context("untraceable pointer")?;
        match r.origin {
            Origin::Parameter(slot) => Ok((slot, None)),
            Origin::Literal => bail!("no object for a literal"),
            Origin::Result(call) | Origin::Element(call) => {
                places.get(&call).copied().context("no result place")
            }
            Origin::Issue(head) => {
                if let Some(call) = self.paths[&head]
                    .iter()
                    .rev()
                    .find_map(|k| self.returned_by.get(k))
                {
                    return places.get(call).copied().context("no reborrowed place");
                }
                let root = &self.loans[&self.paths[&head][0]];
                match self.references.get(&root.receipt).map(|r| r.origin) {
                    None => Ok((root.owner, None)),
                    Some(Origin::Parameter(slot)) => Ok((slot, None)),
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
        let mut latest = BTreeMap::new();
        let mut contents = BTreeMap::new();
        let mut writable = BTreeMap::new();
        let mut weakened = BTreeSet::new();
        // The object named beside a reference and the one reached
        // through it in a later operation must be the same.
        let mut targets = BTreeMap::new();
        let mut places = BTreeMap::new();
        for (&receipt, r) in &sources.references {
            if let Origin::Result(call) | Origin::Element(call) = r.origin {
                places.entry(call).or_insert((r.slot, Some(receipt)));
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
            let current = |place: Address| -> Result<Contents> {
                let since = *latest.get(&place).context("no current contents")?;
                Ok(Contents {
                    root: place.0,
                    since,
                })
            };
            let mut need = None;
            match &e.action {
                Enter { slot } => {
                    latest.insert((*slot, None), id);
                }
                Write { target, input, .. } => {
                    if !reference(&f.bindings[target.slot].ty) {
                        if !matches!(input,Input::From(k) if sources.results.contains_key(k)) {
                            deliver(input, &f.bindings[target.slot].ty)?;
                        }
                        latest.insert((target.slot, None), id);
                    } else if let Some(&place @ (_, Some(first))) = targets.get(&id) {
                        if first == id {
                            latest.insert(place, id);
                        }
                    }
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
                    let ty = match &v.ty {
                        Kind::Mutable(t) => Kind::Value(t.clone()),
                        Kind::Shared(t) if matches!(e.action, Load { .. }) => {
                            Kind::Value(t.clone())
                        }
                        _ => bail!("access without permission"),
                    };
                    let literal = sources
                        .references
                        .get(receipt)
                        .context("missing root")?
                        .origin
                        == Origin::Literal;
                    let place = if literal {
                        ensure!(
                            matches!(e.action, Load { .. })
                                && v.ty.literal_address()
                                && v.ty != Kind::STR,
                            "constant access"
                        );
                        None
                    } else {
                        let place = address(*receipt)?;
                        let root = place.0;
                        let owner = &f.bindings[root];
                        if !reference(&owner.ty) {
                            ensure!(ty == owner.ty, "different referent types");
                        } else {
                            ensure!(
                                root < f.parameters || places.values().any(|&v| v == place),
                                "unidentified external input"
                            );
                        }
                        Some(place)
                    };
                    match &e.action {
                        Load {
                            index,
                            result,
                            direct,
                            ..
                        } => {
                            if index.is_some() {
                                ensure!(
                                    matches!(ty, Kind::Value(Ground::Slice(_))),
                                    "indexed a single value"
                                );
                            } else {
                                ensure!(*result == ty, "wrong dereference type");
                            }
                            ensure!(!takes(result) && !reference(result), "indirect move");
                            let named = match self.events.get(id + 1).map(|e| &e.action) {
                                Some(Write {
                                    target,
                                    input: Input::From(k),
                                    ..
                                }) if *k == id && target.token == f.bindings[target.slot].token => {
                                    ensure!(
                                        f.bindings[target.slot].ty == *result,
                                        "wrong receipt type"
                                    );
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
                    need = place.map(current).transpose()?;
                    if matches!(e.action, Store { .. }) {
                        latest.insert(place.context("no place for a store")?, id);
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
                    let from = current((*slot, None))?;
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
                        latest.remove(&(*slot, None));
                    }
                }
                Call { args, views, .. } => {
                    let mut grants = Vec::new();
                    for (n, input) in args.iter().enumerate() {
                        let Input::From(k) = *input.address(self.events) else {
                            continue;
                        };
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
                                    (source.slot, None)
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
                        grants.push((root, current(root)?));
                    }
                    if !grants.is_empty() {
                        for &(place, old) in &grants {
                            ensure!(
                                latest.insert(place, id) == Some(old.since),
                                "two mutable arguments overlap"
                            )
                        }
                        writable.insert(id, grants.into_iter().map(|(_, c)| c).collect());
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
            targets: targets.into_iter().map(|(k, (s, _))| (k, s)).collect(),
        })
    }
}

// A written dereference has one set of possible objects, even when
// the address received depends on the route. Retain the individual
// objects up to the point where their evidence has been checked.
pub(super) fn joint(file: &File, f: &Function, visits: &mut [Facts<'_>]) -> Result<()> {
    use Action::*;
    let key = |p: Place| (p.token.start, p.token.end, p.slot);
    let mut owners = BTreeMap::<_, BTreeMap<_, _>>::new();
    let mut intervening = BTreeSet::new();
    let mut separate = BTreeSet::new();
    for v in &*visits {
        for end in &v.shared.ends {
            if let Some(last) = end.last() {
                if let Read { source, .. } | Load { source, .. } | Borrow { source, .. } =
                    v.events[last.after].action
                {
                    intervening.insert(key(source));
                }
            }
        }
        for (i, e) in v.events.iter().enumerate() {
            if let Load {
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
            } = e.action
            {
                let root = v.targets.get(&receipt).copied();
                ensure!(
                    v.shared.contents.get(&i).map(|c| c.root) == root
                        && (root.is_some()
                            || matches!(e.action, Load { .. })
                                && v.shared.references[&receipt].origin == Origin::Literal),
                    "different object on this visit"
                );
                let call = match v.shared.references[&receipt].origin {
                    Origin::Result(k) => Some(k),
                    Origin::Issue(k) => v.returned_by.get(&k).copied(),
                    _ => None,
                };
                let result = if let Some(k) = call {
                    let Call { path, .. } = v.events[k].action else {
                        bail!("missing result origin")
                    };
                    Some((path, callee(file, f, v, k)?))
                } else {
                    None
                };
                owners.entry(key(source)).or_default().insert(
                    (root, result.as_ref().map(|(path, _)| path.bounds())),
                    result,
                );
            }
            if let Store {
                target,
                input: Input::From(k),
                ..
            }
            | Write {
                target,
                input: Input::From(k),
                ..
            } = e.action
            {
                if let Load {
                    source,
                    receipt,
                    direct: None,
                    ..
                } = v.events[k].action
                {
                    let same = match e.action {
                        Store { .. } => source.slot == target.slot,
                        _ => v.targets.get(&receipt) == Some(&target.slot),
                    };
                    if same {
                        separate.insert(key(source));
                    }
                }
            }
        }
    }
    for v in visits {
        for (i, e) in v.events.iter().enumerate() {
            if let Read { source, .. } | Load { source, .. } | Borrow { source, .. } = e.action {
                if intervening.contains(&key(source)) {
                    v.barriers.insert(i);
                }
            }
            let (Load { source, .. }
            | Store { target: source, .. }
            | DropThrough { target: source, .. }) = e.action
            else {
                continue;
            };
            if matches!(e.action, Load { direct: None, .. })
                && (v.barriers.contains(&i) || separate.contains(&key(source)))
            {
                v.saved.insert(i);
            }
            let mut links = vec![];
            if let Load {
                index: Some(index), ..
            } = &e.action
            {
                links.push(index.brackets);
            }
            let roots = &owners[&key(source)];
            let mut object = Pointee {
                element: matches!(e.action, Load { index: Some(_), .. }),
                pointer: f.bindings[source.slot].label.clone(),
                owner: None,
                alternatives: vec![],
            };
            for (&(s, _), result) in roots {
                use crate::steps::words::Referent;
                let Some(s) = s else {
                    if roots.len() > 1 {
                        object.alternatives.push(Referent::Constant);
                    }
                    continue;
                };
                let b = &f.bindings[s];
                if roots.len() > 1 {
                    if let Some((path, name)) = result {
                        links.push(*path);
                        object.alternatives.push(Referent::Result(name.clone()));
                    } else {
                        links.push(b.token);
                        object.alternatives.push(match &b.ty {
                            Kind::Value(_) => Referent::Local(b.label.clone()),
                            Kind::Shared(t) | Kind::Mutable(t) if s < f.parameters => {
                                Referent::External(t.clone(), b.label.clone())
                            }
                            _ => bail!("missing call at an indirect access"),
                        });
                    }
                } else if !reference(&b.ty) {
                    links.push(b.token);
                    object.owner = Some(b.label.clone());
                }
            }
            v.indirect.insert(i, (object, links));
        }
    }
    Ok(())
}
