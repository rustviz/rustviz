//! Rebuild addresses by unwinding deliveries. The loan graph
//! alone cannot say which field of a shared pointer was passed on.
use super::*;
use chains::Sources;
use history::Object;
use written::Place;

pub(super) struct Objects {
    pub contents: BTreeMap<Id, Contents>,
    pub writable: BTreeMap<Id, Vec<Contents>>,
    pub targets: BTreeMap<Id, Object>,
    pub referents: BTreeMap<Id, Projection>,
}

impl Basis<'_> {
    /// Follow every selection, including those with no BorrowSet
    /// entry. Check the type on both sides of every link.
    fn trace(
        &self,
        s: &Sources,
        slices: &BTreeSet<Id>,
        mut next: Id,
    ) -> Result<(Object, Option<Projection>)> {
        use Action::*;
        let b = &self.f.bindings;
        let mut steps = vec![];
        let result = s.references.get(&next).context("no final pointer")?.slot;
        let (root, call) = loop {
            let supplier = s.references.get(&next).context("unknown supplier")?;
            let (Kind::Shared(want) | Kind::Mutable(want)) = &b[supplier.slot].ty else {
                bail!("not a pointer")
            };
            let k = match self.events[next].action {
                Enter { slot } if slot == supplier.slot && slot < self.f.parameters => {
                    break (slot, None)
                }
                Write {
                    target, ref input, ..
                } if target.slot == supplier.slot => {
                    let Input::From(k) = *input.address(self.events) else {
                        bail!("no address delivery")
                    };
                    ensure!(k < next, "late supplier");
                    k
                }
                _ => bail!("no address supplier"),
            };
            let accepts = |actual: &Ground| {
                if slices.contains(&k) {
                    *actual == Ground::String && *want == Ground::Str
                } else {
                    actual == want
                }
            };
            // A call's declared dependencies do not give us a
            // particular object. Its identity starts at delivery.
            if let Call { result, .. } = &self.events[k].action {
                ensure!(
                    supplier.origin == Origin::Result(k)
                        && matches!(result, Kind::Shared(t)|Kind::Mutable(t) if accepts(t)),
                    "wrong result object"
                );
                break (supplier.slot, Some(k));
            }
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
                    m.definition == f.definition
                        && m.visible
                        && matches!(&f.ty,Kind::Value(t) if accepts(t)),
                    "mistyped field address"
                );
                ensure!(f.path == m.path, "wrong chain of field indices");
                steps.push((&m.path, &m.name, *source, f.token));
            } else {
                let (Kind::Value(t) | Kind::Mutable(t) | Kind::Shared(t)) = &owner.ty;
                ensure!(accepts(t), "incompatible pointee");
            }
            if !through {
                break (source.slot, None);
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
        let input_selected = call.is_none()
            && !b[root].mutable
            && steps.last().is_some_and(|step| step.2.slot == root);
        let mut part: Option<String> = None;
        let mut links = vec![b[root].token];
        let mut path = vec![];
        for (index, member, base, token) in steps.into_iter().rev() {
            part = Some(match part {
                Some(p) => crate::steps::audit::part(&p, member),
                None => member.clone(),
            });
            path.extend_from_slice(index);
            links.extend([base.token, token]);
        }
        let object = Object { root, call, path };
        let Some(part) = part else {
            return Ok((object, None));
        };
        let target = if reference(&b[root].ty) && !input_selected {
            let (Kind::Shared(t) | Kind::Mutable(t)) = &b[result].ty else {
                bail!("no external object")
            };
            Referent::External(t.clone(), b[root].label.clone())
        } else {
            Referent::Local(crate::steps::audit::part(&b[root].label, &part))
        };
        Ok((
            object,
            Some(Projection {
                target,
                part,
                links,
            }),
        ))
    }

    pub(super) fn objects(
        &self,
        sources: &Sources,
        forwarded: &BTreeMap<Id, Vec<Forward>>,
        children: &[Vec<members::Child>],
        slices: &BTreeSet<Id>,
        turns: &[history::Turn],
    ) -> Result<Objects> {
        let f = self.f;
        use Action::*;

        let mut latest = BTreeMap::new();
        let mut installed = BTreeMap::new();
        let mut opaque = BTreeMap::<Object, Id>::new();
        let mut contents = BTreeMap::new();
        let mut writable = BTreeMap::new();
        let mut targets = BTreeMap::new();
        let mut referents = BTreeMap::new();
        for (&receipt, r) in &sources.references {
            if r.origin != Origin::Literal {
                let (p, projection) = self.trace(sources, slices, receipt)?;
                if let Some(projection) = projection {
                    referents.insert(receipt, projection);
                }
                targets.insert(receipt, p);
            }
        }
        let address = |id| targets.get(&id).cloned().context("untraceable address");
        for (id, e) in self.events.iter().enumerate() {
            // A field can keep its own receipt while a contained
            // field gets a new one. Inspect both the actual receipt
            // and the most recent change on any comparable path.
            let current = |object: Object| -> Result<Contents> {
                let root = object.root;
                let last = *latest.get(&object.base()).context("no current contents")?;
                let since = if !object.path.is_empty() {
                    // The first owner can have stopped at an
                    // opaque enum. Check the longest prefix of this
                    // address it tracks. Each further component has
                    // been proved on its own typed pointer above.
                    let owned = f.bindings[root].owned();
                    let base = if owned.is_empty() {
                        *installed
                            .get(&object.base())
                            .context("uninstalled address root")?
                    } else {
                        let (index, _) = owned
                            .iter()
                            .enumerate()
                            .rev()
                            .find(|(_, m)| object.path.starts_with(&m.path))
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
                            (p.base() == object.base()
                                && p.path.iter().zip(&object.path).all(|(a, b)| a == b))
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
                Enter { slot } => {
                    latest.insert((*slot, None), id);
                    installed.insert((*slot, None), id);
                }
                Write { target, input, .. } if reference(&f.bindings[target.slot].ty) => {
                    if let Input::From(k) = *input.address(self.events) {
                        if matches!(self.events[k].action, Call { .. }) {
                            let base = (target.slot, Some(k));
                            ensure!(installed.insert(base, id).is_none(), "two first deliveries");
                            latest.insert(base, id);
                        }
                    }
                }
                WriteField { target, .. } | Write { target, .. }
                    if !reference(&f.bindings[target.slot].ty) =>
                {
                    latest.insert((target.slot, None), id);
                    if matches!(e.action, Write { .. }) {
                        installed.insert((target.slot, None), id);
                    }
                    if let WriteField { field, .. } = &e.action {
                        opaque.insert(
                            Object {
                                root: target.slot,
                                call: None,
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
                                m.definition == s.definition && m.path == s.path && m.visible,
                                "wrong projected object"
                            );
                            root.path.extend_from_slice(&m.path);
                            s.ty.clone()
                        }
                    };
                    match &e.action {
                        Load { result, direct, .. } => {
                            // A tag test takes no value out of the enum. It
                            // consumes the tag at the very next switch.
                            let inspect = turns
                                .iter()
                                .any(|t| t.input == Input::From(id) && tag_test(t));
                            ensure!(
                                *result == ty
                                    && if inspect {
                                        direct.is_none()
                                            && field.is_none()
                                            && matches!(ty, Kind::Value(Ground::Whole(_)))
                                    } else {
                                        !takes(&ty)
                                    },
                                "indirect move"
                            );
                            let named = match self.events.get(id + 1).map(|e| &e.action) {
                                Some(Write {
                                    target,
                                    input: Input::From(k),
                                    ..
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
                            match &self.events.get(*k).context("unknown store input")?.action {
                                Save { result, .. } => *result == ty,
                                _ => supply(f, self.events, *k)? == &ty,
                            },
                            "wrong contents delivered"
                        ),
                        DropThrough { .. } => ensure!(drops(&ty), "unnecessary indirect drop"),
                        _ => {}
                    }
                    need = Some(current(root.clone())?);
                    if matches!(e.action, Store { .. }) {
                        latest.insert(root.base(), id);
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
                        latest.remove(&(*slot, None));
                    }
                }
                Call { args, .. } => {
                    let mut grants = vec![];
                    let mut granted = BTreeSet::new();
                    let mut prefixes = BTreeSet::new();
                    for input in args {
                        let Input::From(k) = *input.address(self.events) else {
                            continue;
                        };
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
                        let mut prefix = Object {
                            root: p.root,
                            call: p.call,
                            path: vec![],
                        };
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
                            latest.insert(old.object.base(), id);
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
            targets,
            referents,
        })
    }
}

// A written dereference has one set of possible objects, even when
// the address received depends on the route. Retain the individual
// objects up to the point where their evidence has been checked.
pub(super) fn joint(file: &File, f: &Function, visits: &mut [Facts<'_>]) -> Result<()> {
    use Action::*;
    let key = |p: Place| {
        let site = p.occurrence();
        (site.start, site.end, p.slot)
    };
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
                source,
                receipt,
                ref field,
                ..
            }
            | Store {
                target: source,
                receipt,
                ref field,
                ..
            }
            | DropThrough {
                target: source,
                receipt,
                ref field,
            } = e.action
            {
                let root = v
                    .shared
                    .targets
                    .get(&receipt)
                    .context("missing target")?
                    .clone()
                    .select(field.as_ref());
                ensure!(
                    v.shared.contents[&i].object == root,
                    "different object on this visit"
                );
                let call = match v.shared.references[&receipt].origin {
                    Origin::Result(k) => Some(k),
                    Origin::Issue(k) => v.returned_by.get(&k).copied(),
                    _ => None,
                };
                ensure!(root.call == call, "different result on this visit");
                let result = if let Some(k) = call {
                    let Call { path, .. } = v.events[k].action else {
                        bail!("missing result origin")
                    };
                    Some((path, callee(file, f, v, k)?))
                } else {
                    None
                };
                let prefix = v.referents.get(&receipt).map(|p| &p.part);
                let part = match (prefix, field) {
                    (p, None) => p.cloned(),
                    (Some(p), Some(f)) => Some(crate::steps::audit::part(p, &f.spelling)),
                    (None, Some(f)) => Some(f.spelling.clone()),
                };
                ensure!(
                    root.path.is_empty() == part.is_none(),
                    "missing address selection"
                );
                let name = (result, part);
                let address = (
                    root.root,
                    name.0.as_ref().map(|(p, _)| p.bounds()),
                    root.path,
                );
                ensure!(
                    owners
                        .entry(key(source))
                        .or_default()
                        .entry(address)
                        .or_insert_with(|| name.clone())
                        == &name,
                    "different name for one address"
                );
            }
            if let Store {
                target,
                input: Input::From(k),
                ..
            }
            | WriteField {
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
                        _ => v.shared.targets[&receipt].root == target.slot,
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
            let (Load {
                source, ref field, ..
            }
            | Store {
                target: source,
                ref field,
                ..
            }
            | DropThrough {
                target: source,
                ref field,
                ..
            }) = e.action
            else {
                continue;
            };
            if matches!(e.action, Load { direct: None, .. })
                && (v.barriers.contains(&i) || separate.contains(&key(source)))
            {
                v.saved.insert(i);
            }
            let mut links = vec![];
            let roots = &owners[&key(source)];
            let mut object = Pointee {
                pointer: f.bindings[source.slot].label.clone(),
                field: field.as_ref().map(|sel| {
                    crate::steps::audit::part(&f.bindings[source.slot].label, &sel.spelling)
                }),
                owner: None,
                alternatives: vec![],
            };
            for (&(root, _, _), (result, part)) in roots {
                use crate::steps::words::Referent;
                let b = &f.bindings[root];
                let part = part.as_ref();
                let local = || {
                    part.map_or_else(
                        || b.label.clone(),
                        |s| crate::steps::audit::part(&b.label, &s),
                    )
                };
                if roots.len() > 1 {
                    let at = result.as_ref().map_or(b.token, |(p, _)| *p);
                    if !links.contains(&at) {
                        links.push(at);
                    }
                    object.alternatives.push(match (&b.ty, result, part) {
                        (Kind::Value(_), None, _) => Referent::Local(local()),
                        (_, _, Some(part)) => Referent::Projected {
                            base: result
                                .as_ref()
                                .map_or_else(|| b.label.clone(), |(_, n)| n.clone()),
                            field: part.clone(),
                            input: result.is_none(),
                        },
                        (Kind::Shared(t) | Kind::Mutable(t), None, _) if root < f.parameters => {
                            Referent::External(t.clone(), b.label.clone())
                        }
                        (_, Some((_, name)), _) => Referent::Result(name.clone()),
                        _ => bail!("missing call at an indirect access"),
                    });
                } else if !reference(&b.ty) {
                    links.push(b.token);
                    object.owner = Some(local());
                }
            }
            v.indirect.insert(i, (object, links));
        }
    }
    Ok(())
}
